# File::Constants, loaded at the first reference to one of its names (vm.rs lazy_const).
class File < IO
  module Constants
    RDONLY = 0; WRONLY = 1; RDWR = 2; APPEND = 1024; CREAT = 64; EXCL = 128; NONBLOCK = 2048; TRUNC = 512; NOCTTY = 256; BINARY = 0; SHARE_DELETE = 0; SYNC = 1052672; DSYNC = 4096; NOFOLLOW = 131072; DIRECTORY = 65536; TMPFILE = 4259840; NOATIME = 262144
    LOCK_SH = 1; LOCK_EX = 2; LOCK_NB = 4; LOCK_UN = 8; NULL = "/dev/null"
    FNM_SYSCASE = 0; FNM_NOESCAPE = 1; FNM_PATHNAME = 2; FNM_DOTMATCH = 4; FNM_CASEFOLD = 8; FNM_EXTGLOB = 16; FNM_SHORTNAME = 0
  end
end
class IO
  include File::Constants
  READABLE = 1; PRIORITY = 2; WRITABLE = 4
  SEEK_SET = 0; SEEK_CUR = 1; SEEK_END = 2; SEEK_DATA = 3; SEEK_HOLE = 4
end
