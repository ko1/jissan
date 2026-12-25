# Which methods of the program a function of the C API calls: every method that garuby's could go through is one that notes its call.
$LOAD_PATH.unshift ARGV[0]; require "own"
O = Own
RD, WR = IO.pipe
WR.write "line\nmore"
FD_MAX = 1 << 20
def fds = Dir.children("/proc/self/fd").size
LOG = []
ON = [false]
def note(k, names)
  names.each do |n|
    old = k.instance_method(n) rescue next
    k.define_method(n) do |*a, **o, &b|
      if ON[0]
        ON[0] = false
        LOG << n
        ON[0] = true
      end
      o.empty? ? old.bind_call(self, *a, &b) : old.bind_call(self, *a, **o, &b)
    end
  end
end
class Er < StandardError; end
St = Struct.new(:a)
class Io < File; end
OBJ = { time: Time.at(5, 6), re: /b(c)?/, md: /b(c)?/.match("abc"), rat: 3r / 4, com: 1i + 2, meth: [].method(:push), st: St.new(1), pr: proc { |x| [:called, x] }, la: ->(x, y) { }, mu: Thread.current, file: File.open("/dev/null"), str: "abc", euc: "abc".encode("EUC-JP"), frz: "x".freeze }
verbose, $VERBOSE = $VERBOSE, nil
note(Time.singleton_class, %i[at new now])
note(Time, %i[utc getlocal utc_offset to_i nsec localtime])
note(Range.singleton_class, %i[new])
note(Regexp.singleton_class, %i[new compile])
note(Regexp, %i[=~ match encoding])
note(MatchData, %i[[] begin])
note(Rational, %i[numerator denominator])
note(Complex, %i[real imaginary])
note(Kernel, %i[format Rational Complex catch enum_for to_enum singleton_class])
note(Kernel.singleton_class, %i[format Rational Complex catch])
note(Encoding.singleton_class, %i[find default_external default_internal compatible?])
note(Encoding, %i[dummy? name to_s])
note(String, %i[encode encoding])
note(Symbol, %i[encoding])
note(Integer, %i[chr])
note(Er.singleton_class, %i[new exception allocate])
note(FrozenError.singleton_class, %i[new])
note(SystemCallError.singleton_class, %i[new])
note(Errno::ENOENT.singleton_class, %i[new])
note(Method, %i[arity])
note(Proc, %i[arity lambda? call])
note(Module.singleton_class, %i[new])
note(Class.singleton_class, %i[new])
note(Module, %i[const_get name])
note(Struct.singleton_class, %i[new])
note(St.singleton_class, %i[new members])
note(Struct, %i[members to_a])
note(binding.class, %i[eval])
note(Thread.singleton_class, %i[current pass])
note(Thread, %i[[] []=])
note(GC.singleton_class, %i[start])
note(Warning.singleton_class, %i[[]])
note(IO, %i[close closed? flush fileno timeout timeout= path getbyte gets write wait binmode sync= external_encoding internal_encoding])
note(IO.singleton_class, %i[new for_fd open])
note(File.singleton_class, %i[new open])
$VERBOSE = verbose

def t(label, f, a = nil, b = nil)
  LOG.clear
  r = begin
    ON[0] = true
    x = O.__send__(f, a, b)
    ON[0] = false
    Exception === x ? [x.class, x.message] : x
  rescue Exception => e
    ON[0] = false
    [:raised, e.class, e.message]
  ensure
    ON[0] = false
  end
  s = r.inspect.gsub(/0x\h+/, "0x")
  $stdout.write("#{label}: #{s} #{LOG.uniq.inspect}\n")
  $stdout.flush
end
%i[time_new time_nano time_num time_num0 time_utc time_9 enc_ext enc_int enc_find enc_chr sys mod_new cat_ eval st_def th_cur gc_start].each { |f| t(f, f) }
t(:time_off, :time_off, OBJ[:time])
t(:time_ts, :time_ts, OBJ[:time])
t(:time_ts_f, :time_ts, 1.5)
t(:time_iv, :time_iv, 3)
t(:time_iv_f, :time_iv, 2.5)
t(:time_iv_neg, :time_iv, -1)
t(:time_iv_negf, :time_iv, -0.5)
t(:range_new, :range_new, 1, 3)
t(:range_bad, :range_new, 1, "a")
t(:reg_new, :reg_new, "a+")
t(:reg_bad, :reg_new, "(")
t(:reg_match, :reg_match, OBJ[:re], "abc")
[0, 1, 2, -1, -5].each { |n| t("reg_nth #{n}", :reg_nth, OBJ[:md], n) }
t(:rational, :rational, 6, 4)
t(:num, :num, OBJ[:rat])
t(:den, :den, OBJ[:rat])
t(:complex, :complex, 1, 2)
t(:real, :real, OBJ[:com])
t(:imag, :imag, OBJ[:com])
t(:fmt, :fmt, "x%%y")
t(:enc_to, :enc_to, "euc-jp")
t(:enc_to_enc, :enc_to, Encoding::UTF_16LE)
t(:enc_to_bad, :enc_to, "nope")
t(:enc_obj, :enc_obj, "a")
t(:enc_obj_sym, :enc_obj, :a)
t(:enc_obj_re, :enc_obj, OBJ[:re])
t(:enc_obj_file, :enc_obj, OBJ[:file])
t(:enc_obj_enc, :enc_obj, Encoding::EUC_JP)
t(:enc_obj_no, :enc_obj, 1)
t(:enc_compat, :enc_compat, "a", OBJ[:euc])
t(:enc_dummy, :enc_dummy, "UTF-16")
t(:str_enc, :str_enc, "abc", "UTF-16LE")
t(:str_conv, :str_conv, "abc", "UTF-16LE")
t(:exc, :exc, Er, "m")
t(:exc_type, :exc, Er, 1)
t(:exc_cstr, :exc_cstr, Er)
t(:raise_, :raise_, Er)
t(:froz, :froz, OBJ[:frz])
t(:enumer, :enumer, [1])
t(:enumer_s, :enumer_s, [1])
t(:arity_m, :arity_m, [])
t(:arity_p, :arity_p, OBJ[:la])
t(:lambda_p, :lambda_p, OBJ[:la])
t(:call_b, :call_b, OBJ[:pr], 4)
t(:path, :path, "File::Stat")
t(:path_no, :path, "RUBY_VERSION")
t(:cls_new, :cls_new, String)
t(:cls_new_bad, :cls_new, Class)
t(:st_new, :st_new, St)
t(:st_smem, :st_smem, St)
t(:st_mem, :st_mem, OBJ[:st])
t(:th_aset, :th_aset, OBJ[:mu], 5)
t(:th_aref, :th_aref, OBJ[:mu])
t(:io_fd, :io_fd, OBJ[:file])
t(:io_fd_no, :io_fd, 5)
t(:io_fd_duck, :io_fd, Class.new { def fileno = 7 }.new)
t(:io_timeout, :io_timeout, OBJ[:file])
t(:io_path, :io_path, OBJ[:file])
t(:io_path_nil, :io_path, RD)
t(:io_byte, :io_byte, RD)
t(:io_gets, :io_gets, RD)
t(:io_write, :io_write, WR, "x")
t(:io_flush, :io_flush, WR)
t(:io_wait, :io_wait, RD)
t(:io_open, :io_open, "/dev/null")
t(:io_closed, :io_closed, OBJ[:file])
t(:io_close, :io_close, OBJ[:file])
t(:io_closed2, :io_closed, OBJ[:file])
t(:io_fd_closed, :io_fd, OBJ[:file])
t(:io_desc, :io_desc, File, "/x")
t(:io_desc_nil, :io_desc, IO)
t(:io_desc_path, :io_desc, IO, 5)
GC.start
n = fds
t(:io_desc_class, :io_desc, String)
$stdout.write("fds after no object was made: #{fds - n}\n")
$stdout.flush
