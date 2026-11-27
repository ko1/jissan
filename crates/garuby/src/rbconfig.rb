# Loaded by `require "rbconfig"` (require.rs): a fixed table, as saruby's fallback.  The oracle's
# rbconfig.rb needs RUBY_VERSION, File.dirname, String#chomp! and Regexp gsub (todo).
module RbConfig
  bindir, name, lib, libprefix, arch, ver = __rbconfig_paths
  base = ver.split("+")[0]
  major, minor, teeny = base.split(".")
  archdir = lib + "/" + arch
  CONFIG = {
    "ruby_install_name" => name, "RUBY_INSTALL_NAME" => name, "RUBY_BASE_NAME" => "ruby", "bindir" => bindir,
    "EXEEXT" => "", "host_os" => "linux", "target_os" => "linux", "arch" => arch, "host" => arch, "sitearch" => arch,
    "MAJOR" => major, "MINOR" => minor, "TEENY" => teeny, "PATCHLEVEL" => "-1", "ruby_version" => ver,
    "RUBY_PROGRAM_VERSION" => base, "RUBY_API_VERSION" => major + "." + minor,
    "rubylibdir" => lib, "rubylibprefix" => libprefix, "archdir" => archdir, "rubyarchdir" => archdir,
    "DLEXT" => "so", "SOEXT" => "so", "LIBEXT" => "a", "OBJEXT" => "o", "PATH_SEPARATOR" => ":",
    "SHELL" => "/bin/sh", "CC" => "gcc", "CPP" => "gcc -E", "ENABLE_SHARED" => "yes",
    "build_os" => "linux", "build" => arch, "AR" => "ar", "STRIP" => "strip",
    "prefix" => bindir, "exec_prefix" => bindir, "libdir" => bindir, "sitedir" => "", "sitelibdir" => "",
    "sitearchdir" => "", "vendordir" => "", "vendorlibdir" => "", "vendorarchdir" => "", "datadir" => "",
    "mandir" => "", "sysconfdir" => "/etc", "localstatedir" => "/var", "configure_args" => "", "CFLAGS" => "", "LDFLAGS" => ""
  }
  MAKEFILE_CONFIG = {}
  CONFIG.each { |k, v| MAKEFILE_CONFIG[k] = v + "" }
  TOPDIR = bindir

  def self.ruby = CONFIG["bindir"] + "/" + CONFIG["ruby_install_name"] + CONFIG["EXEEXT"]
end

CROSS_COMPILING = nil unless defined? CROSS_COMPILING
