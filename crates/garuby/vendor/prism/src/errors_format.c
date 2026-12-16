#include "prism/errors_format.h"

#include "prism/internal/allocator.h"
#include "prism/internal/buffer.h"
#include "prism/internal/diagnostic.h"
#include "prism/internal/encoding.h"
#include "prism/internal/line_offset_list.h"
#include "prism/internal/parser.h"

#include <assert.h>
#include <inttypes.h>
#include <stdbool.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

/*
 * garuby: the windowed layout of prism 2.3.0 (CRuby master) back-ported onto
 * the vendored 2.0.0.rc1: errors on a long line are shown beneath windows of
 * WINDOW columns, so the message grows linearly with the number of errors and
 * the UTF-8 check of the shown lines runs once per line.
 */

/**
 * Check if the source in the given range of lines is valid UTF-8. The indices
 * are zero-based indices into the line offsets list, and the range is
 * inclusive on both ends.
 */
static bool
lines_are_utf8(const pm_parser_t *parser, size_t start_index, size_t end_index) {
    const pm_line_offset_list_t *line_offsets = &parser->line_offsets;
    const uint8_t *cursor = parser->start + line_offsets->offsets[start_index];
    const uint8_t *end = (end_index + 1 == line_offsets->size) ? parser->end : (parser->start + line_offsets->offsets[end_index + 1]);

    while (cursor < end) {
        size_t width = pm_encoding_utf_8_char_width(cursor, end - cursor);
        if (width == 0) return false;

        cursor += width;
    }

    return true;
}

typedef struct {
    pm_diagnostic_t *diagnostic;
    /* Zero-based line index. */
    uint32_t line_index;
    uint32_t column_start;
    uint32_t column_end;
    size_t idx;
} pm_rich_error_t;

static int
pm_rich_error_compare(const void *a, const void *b) {
    const pm_rich_error_t *left = (const pm_rich_error_t *) a;
    const pm_rich_error_t *right = (const pm_rich_error_t *) b;

    if (left->line_index != right->line_index) {
        return (left->line_index < right->line_index) ? -1 : 1;
    }

    if (left->column_start != right->column_start) {
        return (left->column_start < right->column_start) ? -1 : 1;
    }

    if (left->idx != right->idx) {
        return (left->idx < right->idx) ? 1 : -1;
    }

    return 0;
}

/** The displayed number of a zero-based line index. */
static int32_t
pm_line_number(const pm_parser_t *parser, uint32_t line_index) {
    return (int32_t) ((uint32_t) parser->start_line + line_index);
}

/**
 * Return the zero-based index of the last line of the source that can be
 * displayed. When the source ends with a newline, the empty line after it is
 * not displayed.
 */
static uint32_t
pm_rich_errors_final_line(const pm_parser_t *parser) {
    const pm_line_offset_list_t *line_offsets = &parser->line_offsets;
    uint32_t final_line = (uint32_t) (line_offsets->size - 1);

    if (final_line > 0 && (parser->start + line_offsets->offsets[final_line]) == parser->end) {
        final_line--;
    }

    return final_line;
}

/**
 * Find the range of lines that may be displayed around an error on the given
 * line: up to two lines of context on either side of it, limited to the lines
 * in the source. The error's own line is always included.
 */
static void
pm_rich_error_context(uint32_t line, uint32_t final_line, uint32_t *first, uint32_t *last) {
    *first = (line > 2) ? (line - 2) : 0;
    *last = (final_line > line && final_line - line > 2) ? (line + 2) : final_line;
    if (*last < line) *last = line;
}

/**
 * Check if the source that will be displayed for the given rich errors is
 * valid UTF-8. That is each error's line and the lines of context around it.
 * The errors must be sorted by their line. Each line is checked at most once,
 * so that many errors on the same long line cost time proportional to the
 * line, not to the line times the number of errors.
 */
static bool
rich_errors_are_utf8(const pm_parser_t *parser, size_t nerrors, const pm_rich_error_t *rich_errors) {
    uint32_t final_line = pm_rich_errors_final_line(parser);
    size_t checked_index = 0;

    for (size_t idx = 0; idx < nerrors; idx++) {
        uint32_t first_line;
        uint32_t last_line;
        pm_rich_error_context(rich_errors[idx].line_index, final_line, &first_line, &last_line);

        size_t start_index = (size_t) first_line;
        size_t end_index = (size_t) last_line;

        if (start_index < checked_index) start_index = checked_index;
        if (start_index > end_index) continue;

        if (!lines_are_utf8(parser, start_index, end_index)) return false;
        checked_index = end_index + 1;
    }

    return true;
}

#define COLOR_BOLD "\033[1m"
#define COLOR_GRAY "\033[2m"
#define COLOR_RED "\033[1;31m"
#define COLOR_RESET "\033[m"
#define TRUNCATE 30

/* The maximum number of columns of a line that errors are displayed beneath
 * before the line is displayed again. This must be at least TRUNCATE so that
 * every window after the first on a line starts with a truncated line. Lines
 * of context are cut off at the same width. */
#define WINDOW 80

typedef struct {
    /** The type of formatting to use when formatting the errors. */
    pm_errors_format_type_t type;

    /** The number of columns of the widest line number that will be displayed. */
    uint8_t width;
} pm_error_line_format_t;

static void
pm_buffer_append_repeated(pm_buffer_t *buffer, char byte, size_t count) {
    while (count-- > 0) pm_buffer_append_byte(buffer, (uint8_t) byte);
}

static uint8_t
pm_line_number_width(int32_t line) {
    char digits[16];
    return (uint8_t) snprintf(digits, sizeof(digits), "%" PRIi32, line);
}

/**
 * Initialize the given line format struct based on whether or not to highlight
 * the line and the first and last line indices that will be displayed. The
 * widest number is at an endpoint or at the signed 32-bit wraparound.
 */
static void
pm_error_line_format_init(pm_error_line_format_t *format, pm_errors_format_type_t format_type, const pm_parser_t *parser, uint32_t first_line, uint32_t last_line) {
    uint8_t first_width = pm_line_number_width(pm_line_number(parser, first_line));
    uint8_t last_width = pm_line_number_width(pm_line_number(parser, last_line));

    uint32_t wrap_index = (uint32_t) INT32_MAX - (uint32_t) parser->start_line;
    if (first_line <= wrap_index && last_line > wrap_index) last_width = 11;

    *format = (pm_error_line_format_t) {
        .type = format_type,
        .width = (first_width > last_width) ? first_width : last_width
    };
}

static void
pm_error_line_format_number(const pm_error_line_format_t *format, pm_buffer_t *buffer, int32_t line) {
    if (format->type > PM_ERRORS_FORMAT_PLAIN) pm_buffer_append_string(buffer, COLOR_GRAY, strlen(COLOR_GRAY));
    pm_buffer_append_format(buffer, "%*" PRIi32 " | ", (int) format->width, line);
    if (format->type > PM_ERRORS_FORMAT_PLAIN) pm_buffer_append_string(buffer, COLOR_RESET, strlen(COLOR_RESET));
}

static void
pm_error_line_format_blank(const pm_error_line_format_t *format, pm_buffer_t *buffer) {
    if (format->type > PM_ERRORS_FORMAT_PLAIN) pm_buffer_append_string(buffer, COLOR_GRAY, strlen(COLOR_GRAY));
    pm_buffer_append_repeated(buffer, ' ', (size_t) format->width + 1);
    pm_buffer_append_string(buffer, "| ", 2);
    if (format->type > PM_ERRORS_FORMAT_PLAIN) pm_buffer_append_string(buffer, COLOR_RESET, strlen(COLOR_RESET));
}

static void
pm_error_line_format_divider(const pm_error_line_format_t *format, pm_buffer_t *buffer) {
    if (format->type > PM_ERRORS_FORMAT_PLAIN) pm_buffer_append_string(buffer, COLOR_GRAY, strlen(COLOR_GRAY));
    pm_buffer_append_string(buffer, "  ", 2);
    pm_buffer_append_repeated(buffer, '~', (size_t) format->width + 4);
    if (format->type > PM_ERRORS_FORMAT_PLAIN) pm_buffer_append_string(buffer, COLOR_RESET, strlen(COLOR_RESET));
    pm_buffer_append_byte(buffer, '\n');
}

/**
 * Advance the given column of the line that begins at start by whole
 * characters until it reaches the given limit, and return the number of
 * characters passed over. A byte that does not begin a valid character, or
 * that is past the end of the source, counts as one character.
 */
static size_t
pm_error_advance_columns(const pm_parser_t *parser, const uint8_t *start, size_t *column, size_t limit) {
    size_t count = 0;

    while (*column < limit) {
        const uint8_t *cursor = start + *column;
        size_t char_width = 1;

        if ((cursor < parser->end) && (*cursor >= 0x80)) {
            char_width = pm_parser_encoding_char_width(parser, cursor, parser->end - cursor);
            if (char_width == 0) char_width = 1;
        }

        *column += char_width;
        count++;
    }

    return count;
}

static void
pm_error_format_line(const pm_parser_t *parser, pm_buffer_t *buffer, const pm_error_line_format_t *format, uint32_t line, uint32_t column_start, uint32_t column_end) {
    size_t index = line;
    assert(index < parser->line_offsets.size);

    const uint8_t *start = parser->start + parser->line_offsets.offsets[index];
    const uint8_t *end;

    if (index >= parser->line_offsets.size - 1) {
        end = parser->end;
    } else {
        end = parser->start + parser->line_offsets.offsets[index + 1];
    }

    pm_error_line_format_number(format, buffer, pm_line_number(parser, line));

    bool truncate_start = column_start >= TRUNCATE;
    const uint8_t *display_start = truncate_start ? (start + column_start) : start;

    /* Written to avoid computing start + column_end, which could be more than
     * one past the end of the source. The walk to find a character boundary
     * begins at the displayed start so its cost is bounded by the width. */
    bool truncate_end = false;
    if ((column_end != 0) && ((end - start) - ((ptrdiff_t) column_end) >= TRUNCATE)) {
        const uint8_t *end_candidate = start + column_end + TRUNCATE;

        for (const uint8_t *cursor = display_start; cursor < end_candidate;) {
            size_t char_width = pm_parser_encoding_char_width(parser, cursor, parser->end - cursor);

            if (char_width == 0) break;

            if (cursor + char_width > end_candidate) {
                end_candidate = cursor;
                break;
            }

            cursor += char_width;
        }

        end = end_candidate;
        truncate_end = true;
    }

    if (truncate_start) pm_buffer_append_string(buffer, "... ", 4);
    pm_buffer_append_string(buffer, (const char *) display_start, (size_t) (end - display_start));

    if (truncate_end) {
        pm_buffer_append_string(buffer, " ...\n", 5);
    } else if (end == parser->end && end > parser->start && end[-1] != '\n') {
        pm_buffer_append_byte(buffer, '\n');
    }
}

/**
 * Display a line of context around an error, which is cut off at the same width
 * as a window so that a long line does not dominate the output.
 */
static void
pm_error_format_context_line(const pm_parser_t *parser, pm_buffer_t *buffer, const pm_error_line_format_t *format, uint32_t line) {
    pm_buffer_append_string(buffer, "  ", 2);
    pm_error_format_line(parser, buffer, format, line, 0, WINDOW);
}

static void
pm_rich_errors_format(const pm_parser_t *parser, pm_buffer_t *buffer, pm_errors_format_type_t format_type, size_t nerrors, pm_rich_error_t *rich_errors, bool inline_messages) {
    uint32_t final_line = pm_rich_errors_final_line(parser);

    uint32_t first_displayed_line;
    uint32_t last_displayed_line;
    uint32_t unused_line;
    pm_rich_error_context(rich_errors[0].line_index, final_line, &first_displayed_line, &unused_line);
    pm_rich_error_context(rich_errors[nerrors - 1].line_index, final_line, &unused_line, &last_displayed_line);

    pm_error_line_format_t format;
    pm_error_line_format_init(&format, format_type, parser, first_displayed_line, last_displayed_line);

    /* The errors on a line are split into windows of at most WINDOW columns.
     * Each window displays its own slice of the line, and the markers beneath
     * it are padded relative to the start of that slice and cut off at its
     * end. */
    uint32_t last_line = 0;
    uint32_t window_column_start = 0;
    uint32_t window_column_end = 0;
    size_t window_end_idx = 0;

    for (size_t idx = 0; idx < nerrors; idx++) {
        pm_rich_error_t *rich_error = rich_errors + idx;

        uint32_t first_context = (rich_error->line_index > 2) ? (rich_error->line_index - 2) : 0;
        if (idx != 0) {
            if (rich_error->line_index > last_line && rich_error->line_index - last_line > 3) {
                pm_error_line_format_divider(&format, buffer);
            }
            if (last_line >= rich_error->line_index) first_context = rich_error->line_index;
            else if (first_context <= last_line) first_context = last_line + 1;
        }

        for (uint32_t line = first_context; line < rich_error->line_index; line++) {
            pm_error_format_context_line(parser, buffer, &format, line);
        }

        /* A new window: the first error, a new line, or too far to the right. */
        if (idx == window_end_idx) {
            switch (format_type) {
                case PM_ERRORS_FORMAT_PLAIN:
                    pm_buffer_append_string(buffer, "> ", 2);
                    break;
                case PM_ERRORS_FORMAT_STYLE:
                    pm_buffer_append_format(buffer, "%s", COLOR_BOLD "> " COLOR_RESET);
                    break;
                case PM_ERRORS_FORMAT_COLOR:
                    pm_buffer_append_format(buffer, "%s", COLOR_RED "> " COLOR_RESET);
                    break;
            }

            window_column_start = (rich_error->column_start >= TRUNCATE) ? rich_error->column_start : 0;
            uint32_t window_limit = window_column_start + WINDOW;

            window_column_end = rich_error->column_end;
            for (window_end_idx = idx + 1; window_end_idx < nerrors; window_end_idx++) {
                const pm_rich_error_t *next_error = &rich_errors[window_end_idx];
                if ((next_error->line_index != rich_error->line_index) || (next_error->column_start >= window_limit)) break;
                if (next_error->column_end > window_column_end) window_column_end = next_error->column_end;
            }

            if (window_column_end > window_limit) window_column_end = window_limit;
            pm_error_format_line(parser, buffer, &format, rich_error->line_index, rich_error->column_start, window_column_end);
        }

        const uint8_t *start = parser->start + parser->line_offsets.offsets[rich_error->line_index];
        if (start == parser->end) pm_buffer_append_byte(buffer, '\n');

        /* Note that this doesn't take into account the width of the actual
         * character when displayed in the terminal. */
        pm_buffer_append_string(buffer, "  ", 2);
        pm_error_line_format_blank(&format, buffer);

        size_t column = 0;
        if (window_column_start > 0) {
            pm_buffer_append_string(buffer, "    ", 4);
            column = window_column_start;
        }

        pm_buffer_append_repeated(buffer, ' ', pm_error_advance_columns(parser, start, &column, rich_error->column_start));

        switch (format_type) {
            case PM_ERRORS_FORMAT_PLAIN:
                pm_buffer_append_byte(buffer, '^');
                break;
            case PM_ERRORS_FORMAT_STYLE:
                pm_buffer_append_format(buffer, "%s^", COLOR_BOLD);
                break;
            case PM_ERRORS_FORMAT_COLOR:
                pm_buffer_append_format(buffer, "%s^", COLOR_RED);
                break;
        }

        /* The caret marks the first character of the error, and the tildes
         * mark the rest of it, up to the end of the window. */
        pm_error_advance_columns(parser, start, &column, column + 1);
        size_t tilde_limit = (rich_error->column_end < window_column_end) ? rich_error->column_end : window_column_end;
        pm_buffer_append_repeated(buffer, '~', pm_error_advance_columns(parser, start, &column, tilde_limit));

        if (format_type != PM_ERRORS_FORMAT_PLAIN) {
            pm_buffer_append_format(buffer, "%s", COLOR_RESET);
        }

        if (inline_messages) {
            const char *message = pm_diagnostic_message(rich_error->diagnostic);

            pm_buffer_append_byte(buffer, ' ');
            pm_buffer_append_string(buffer, message, strlen(message));
        }

        pm_buffer_append_byte(buffer, '\n');

        /* Lines of padding after the diagnostic, depending on where the next
         * diagnostic is; the context after the last error is limited to the
         * source. */
        last_line = rich_error->line_index;
        uint32_t last_context = final_line;
        if (idx + 1 < nerrors) {
            uint32_t next_line = rich_errors[idx + 1].line_index;
            last_context = (next_line > last_line) ? next_line - 1 : last_line;
        }

        for (uint32_t count = 0; count < 2 && last_line < last_context; count++) {
            pm_error_format_context_line(parser, buffer, &format, ++last_line);
        }
    }
}

static void
pm_rich_error_init(const pm_parser_t *parser, pm_rich_error_t *rich_error, pm_diagnostic_t *diagnostic, pm_location_t *location) {
    const pm_line_offset_list_t *line_offsets = &parser->line_offsets;
    /* start_line 0: the line is the zero-based index */
    pm_line_column_t start_line_column = pm_line_offset_list_line_column(line_offsets, location->start, 0);
    pm_line_column_t end_line_column = pm_line_offset_list_line_column(line_offsets, location->start + location->length, 0);

    uint32_t column_end;
    if (start_line_column.line == end_line_column.line) {
        column_end = end_line_column.column;
    } else {
        column_end = (uint32_t) (line_offsets->offsets[(uint32_t) start_line_column.line + 1] - line_offsets->offsets[(uint32_t) start_line_column.line] - 1);
    }

    /* Ensure we have at least one column of error. */
    if (start_line_column.column == column_end) column_end++;

    *rich_error = (pm_rich_error_t) {
        .diagnostic = diagnostic,
        .line_index = (uint32_t) start_line_column.line,
        .column_start = start_line_column.column,
        .column_end = column_end
    };
}

pm_error_level_t
pm_errors_format(const pm_parser_t *parser, pm_buffer_t *buffer, pm_errors_format_type_t format_type) {
    size_t nerrors = parser->error_list.size;
    assert(nerrors > 0);

    int filepath_length = (int) pm_string_length(&parser->filepath);
    const char *filepath = (const char *) pm_string_source(&parser->filepath);

    size_t rich_errors_size = nerrors * sizeof(pm_rich_error_t);
    if (rich_errors_size / sizeof(pm_rich_error_t) != nerrors) abort();

    pm_rich_error_t *rich_errors = xmalloc(rich_errors_size);
    if (rich_errors == NULL) abort();

    size_t rich_errors_idx = 0;

    for (pm_diagnostic_t *diagnostic = (pm_diagnostic_t *) parser->error_list.head; diagnostic != NULL; diagnostic = (pm_diagnostic_t *) diagnostic->node.next) {
        pm_location_t location = pm_diagnostic_location(diagnostic);

        switch (pm_diagnostic_error_level(diagnostic)) {
          case PM_ERROR_LEVEL_SYNTAX: {
            pm_rich_error_init(parser, &rich_errors[rich_errors_idx], diagnostic, &location);
            rich_errors[rich_errors_idx].idx = rich_errors_idx;
            rich_errors_idx++;
            break;
          }
          case PM_ERROR_LEVEL_ARGUMENT: {
            /* If we get an argument error, we want to format it and return it
             * immediately. They should include a snippet of the source if
             * possible. */
            pm_rich_error_init(parser, rich_errors, diagnostic, &location);
            pm_buffer_append_format(
                buffer,
                "%.*s:%" PRIi32 ": %s",
                filepath_length,
                filepath,
                pm_line_offset_list_line(&parser->line_offsets, location.start, parser->start_line),
                pm_diagnostic_message(diagnostic)
            );

            if (rich_errors_are_utf8(parser, 1, rich_errors)) {
                pm_buffer_append_byte(buffer, '\n');
                pm_rich_errors_format(parser, buffer, format_type, 1, rich_errors, false);
            }

            xfree_sized(rich_errors, rich_errors_size);
            return PM_ERROR_LEVEL_ARGUMENT;
          }
          case PM_ERROR_LEVEL_LOAD: {
            /* If we get a load error, we want to format it and return it
             * immediately. It should only include the diagnostic message. */
            const char *message = pm_diagnostic_message(diagnostic);
            pm_buffer_append_string(buffer, message, strlen(message));

            xfree_sized(rich_errors, rich_errors_size);
            return PM_ERROR_LEVEL_LOAD;
          }
        }
    }

    assert(rich_errors_idx == nerrors);

    /* The header displays the line of the first error in parse order, which
     * is the first entry in the array because it has not been sorted yet. */
    pm_buffer_append_format(
        buffer,
        "%.*s:%" PRIi32 ": syntax error%s found\n",
        filepath_length,
        filepath,
        pm_line_number(parser, rich_errors[0].line_index),
        (nerrors > 1) ? "s" : ""
    );

    /* The errors are displayed in the order that they appear in the source. */
    qsort(rich_errors, nerrors, sizeof(pm_rich_error_t), pm_rich_error_compare);

    if (rich_errors_are_utf8(parser, nerrors, rich_errors)) {
        pm_rich_errors_format(parser, buffer, format_type, nerrors, rich_errors, true);
    } else {
        /* Content that is not valid UTF-8: no source snippets, as the terminal
         * may not handle it. */
        for (size_t idx = 0; idx < nerrors; idx++) {
            pm_rich_error_t *rich_error = &rich_errors[idx];

            if (idx > 0) pm_buffer_append_byte(buffer, '\n');
            pm_buffer_append_format(
                buffer,
                "%.*s:%" PRIi32 ": %s",
                filepath_length,
                filepath,
                pm_line_number(parser, rich_error->line_index),
                pm_diagnostic_message(rich_error->diagnostic)
            );
        }
    }

    xfree_sized(rich_errors, rich_errors_size);
    return PM_ERROR_LEVEL_SYNTAX;
}
