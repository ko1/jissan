# RUBY_VERSION and the others (RUBY_ENGINE is "ruby", RUBY_DESCRIPTION says garuby), File's separators.
p RUBY_VERSION.class, RUBY_VERSION =~ /\A\d+\.\d+\.\d+\z/ ? :version : RUBY_VERSION
p RUBY_PLATFORM.class, RUBY_RELEASE_DATE.class, RUBY_PATCHLEVEL.class
p RUBY_ENGINE.class, RUBY_ENGINE_VERSION.class, RUBY_DESCRIPTION.class
p RUBY_ENGINE == "ruby" ? RUBY_ENGINE_VERSION == RUBY_VERSION : true
p defined?(RUBY_PLATFORM), Object.const_get(:RUBY_VERSION) == RUBY_VERSION
p File::SEPARATOR, File::Separator, File::ALT_SEPARATOR, File::PATH_SEPARATOR
