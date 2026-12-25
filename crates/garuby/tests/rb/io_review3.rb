# Reads and writes that share a position, text that is converted (UTF-16, ISO-8859-1, "rt"), the encodings and flags of
# reopen, and options that are wrong.
require "tmpdir"
$VERBOSE = nil

# min_write_nonblock
Dir.mktmpdir do |dir|
  Dir.chdir(dir) do
    File.write("a", "l1\nl2\nl3\n"); File.open("a", "r+") { |f| f.gets; f.write_nonblock("XX") }; p File.read("a")
  end
end

# min_syswrite
Dir.mktmpdir do |dir|
  Dir.chdir(dir) do
    File.write("a", "l1\nl2\nl3\n"); File.open("a", "r+") { |f| f.gets; f.syswrite("XX") }; p File.read("a")
  end
end

# min_pwrite_stale
Dir.mktmpdir do |dir|
  Dir.chdir(dir) do
    File.write("a", "l1\nl2\nl3\n"); File.open("a", "r+") { |f| f.gets; f.pwrite("XX", 3); p f.gets }
  end
end

# min_pread_pending
Dir.mktmpdir do |dir|
  Dir.chdir(dir) do
    File.write("a", "0123456789"); File.open("a", "r+") { |f| f.write("XY"); p f.pread(4, 0) }
  end
end

# pread_writeonly
Dir.mktmpdir do |dir|
  Dir.chdir(dir) do
    File.open("a", "w") { |f| (p f.pread(0, 0)) rescue p $!.class; (p f.pread(1, 0)) rescue p $!.class }
  end
end

# min_utf16_gets
Dir.mktmpdir do |dir|
  Dir.chdir(dir) do
    File.binwrite("a", "ab\ncd\n".encode("UTF-16LE")); p(File.foreach("a", mode: "rb:UTF-16LE:UTF-8").to_a) rescue p $!
  end
end

# set_enc_rb
Dir.mktmpdir do |dir|
  Dir.chdir(dir) do
    File.binwrite("a", "ab".encode("UTF-16LE")); (File.open("a", "rb") { |f| f.set_encoding("UTF-16LE:UTF-8"); p f.read }) rescue p $!
  end
end

# set_enc_wb
Dir.mktmpdir do |dir|
  Dir.chdir(dir) do
    (File.open("a", "wb") { |f| f.set_encoding("UTF-16LE"); f.write "ab" }) rescue p $!; p File.binread("a")
  end
end

# set_enc_pipe
Dir.mktmpdir do |dir|
  Dir.chdir(dir) do
    r, w = IO.pipe; (w.set_encoding("UTF-16LE"); w.write "ab"; w.close; p r.read) rescue p $!
  end
end

# utf16_bom_write
Dir.mktmpdir do |dir|
  Dir.chdir(dir) do
    File.open("a", "wb:UTF-16") { |f| f.write "a"; f.write "b" }; p File.binread("a")
  end
end

# rt_read_n
Dir.mktmpdir do |dir|
  Dir.chdir(dir) do
    File.binwrite("a", "a\r\nb\r\n"); File.open("a", "rt") { |f| p f.read(4), f.read }; File.open("a", "rt") { |f| p f.getbyte, f.getbyte, f.getbyte }
  end
end

# gets_sep_conv
Dir.mktmpdir do |dir|
  Dir.chdir(dir) do
    File.binwrite("a", "a\xe9b\n".b); File.open("a", "r:iso-8859-1:utf-8") { |f| p f.gets("é") }
  end
end

# bad_ext_enc
Dir.mktmpdir do |dir|
  Dir.chdir(dir) do
    File.write("a", "x"); begin; File.open("a", external_encoding: "nosuch") { |f| p f.read }; rescue => e; p e; end
  end
end

# popen_dup_redirect
Dir.mktmpdir do |dir|
  Dir.chdir(dir) do
    begin; IO.popen("echo x", out: "o") { |i| p i.read }; rescue => e; p e; end
  end
end

# parent_buffer_redirect
Dir.mktmpdir do |dir|
  Dir.chdir(dir) do
    File.open("o", "w") { |h| h.write "pre"; system("echo mid", out: h); h.write "post" }; p File.read("o")
  end
end

# gone_cwd_min
Dir.mktmpdir do |dir|
  Dir.chdir(dir) do
    d = Dir.pwd + "/g"; Dir.mkdir(d); Dir.chdir(d); Dir.rmdir(d); begin; p File.expand_path("tmp"); rescue => e; p e; end
  end
end

# lineno_flush
Dir.mktmpdir do |dir|
  Dir.chdir(dir) do
    f = File.open("a", "w+"); f.write "q"; f.lineno; p File.size("a"); f.close
  end
end

# ungetc_conv
Dir.mktmpdir do |dir|
  Dir.chdir(dir) do
    File.binwrite("a", "\xE9\xE8z".b); File.open("a", "r:iso-8859-1:utf-8") { |f| c = f.getc; f.ungetc(c); p c, f.read }
  end
end

# limit_conv
Dir.mktmpdir do |dir|
  Dir.chdir(dir) do
    File.binwrite("a", "\xE9\xE8z\n".b); File.open("a", "r:iso-8859-1:utf-8") { |f| p f.gets(2), f.gets(2), f.gets(2) }
  end
end

# each_char_conv_bad
Dir.mktmpdir do |dir|
  Dir.chdir(dir) do
    File.binwrite("a", "a\xE9\rb".b); File.open("a", "r:utf-8:iso-8859-1") { |f| p f.getc; begin; p f.getc; rescue => e; p e; end }
  end
end

# u16_getc_unget
Dir.mktmpdir do |dir|
  Dir.chdir(dir) do
    File.binwrite("a", "ab".encode("UTF-16LE")); begin; File.open("a", "rb:UTF-16LE:UTF-8") { |f| c = f.getc; f.ungetc(c); p f.read }; rescue => e; p e; end
  end
end

# ungetc_noconv
Dir.mktmpdir do |dir|
  Dir.chdir(dir) do
    File.write("a", "éèz"); File.open("a") { |f| c = f.getc; f.ungetc(c); p f.read }
  end
end

# reopen_sync
Dir.mktmpdir do |dir|
  Dir.chdir(dir) do
    f = File.open("a", "w"); f.sync = true; f.reopen("b", "w"); p f.sync; f.reopen("b"); p f.sync; g = File.open("c", "w"); g.sync = true; f.reopen(g); p f.sync
  end
end

# ungetc_after_write
Dir.mktmpdir do |dir|
  Dir.chdir(dir) do
    File.write("a", "0123456789"); f = File.open("a", "r+"); f.write("XY"); f.ungetc("T"); p File.read("a"), f.read; f.close; p File.read("a")
  end
end

# u16_noconv
Dir.mktmpdir do |dir|
  Dir.chdir(dir) do
    File.binwrite("a", "ab\ncd\n".encode("utf-16le")); p File.open("a", "rb:utf-16le") { |f| f.readlines }
  end
end

# u16_bom
Dir.mktmpdir do |dir|
  Dir.chdir(dir) do
    File.binwrite("a", "﻿ab\ncd\n".encode("utf-16le")); begin; p File.open("a", "rb:bom|utf-16le:utf-8") { |f| f.each_line.to_a }; rescue => e; p e; end
  end
end

# u16be
Dir.mktmpdir do |dir|
  Dir.chdir(dir) do
    File.binwrite("a", "ab\ncd\n".encode("utf-16be")); begin; p File.open("a", "rb:utf-16be:utf-8") { |f| f.each_line.to_a }; rescue => e; p e; end
  end
end

# reopen_enc
Dir.mktmpdir do |dir|
  Dir.chdir(dir) do
    File.write("a", "あ\n"); f = File.open("a", "rb"); f.reopen("a", "r"); p f.gets, f.binmode?, f.external_encoding; f = File.open("a", "r:iso-8859-1"); f.reopen("a"); p f.external_encoding; f.reopen("a", "r"); p f.external_encoding; f = File.open("a"); f.reopen("a", "rb"); p f.gets.encoding, f.binmode?; f.reopen(File.open("a", "r:utf-16le:utf-8", binmode: true)); p f.external_encoding, f.internal_encoding rescue p $!
  end
end
