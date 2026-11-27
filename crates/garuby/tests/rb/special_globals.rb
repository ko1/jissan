# The special global variables check what they are given (CRuby's hooked variables).
def try(name)
  yield
  p [name, :ok]
rescue => e
  p [name, e.class, e.message]
end
try(:stdout) { $stdout = 1 }
try(:stderr) { $stderr = nil }
try(:rs) { $/ = 3 }
try(:rs_nil) { $/ = nil; $/ = "\n" }
try(:ofs) { $, = 3 }
try(:fs) { $; = 3 }
try(:fs_nil) { $; = nil }
try(:ors) { $\ = 3 }
try(:ors_nil) { $\ = nil }
try(:zero) { $0 = 3 }
try(:pid) { $$ = 3 } rescue p :syntax
try(:match) { $~ = 3 }
try(:match_nil) { $~ = nil }
try(:filename) { $FILENAME = 3 }
try(:load_path) { $LOAD_PATH = [] }
try(:loaded) { $LOADED_FEATURES = [] }
try(:colon) { $: = [] }
try(:dquote) { $" = [] }
try(:verbose) { $VERBOSE = 3; $VERBOSE = false }
try(:debug) { $DEBUG = 3; $DEBUG = false }
try(:stdin) { $stdin = 3; $stdin = nil }
try(:status) { $? = 3 }
try(:lastline) { $_ = 3 }
p $/, $,, $;, $\
$my_global_x = 1
g = global_variables
p g.include?(:$my_global_x), g.include?(:$stdout), g.include?(:$/), g.include?(:$undefined_one), g.include?(:$1), g.include?(:$~)
alias $my_alias_y $my_global_x
p global_variables.include?(:$my_alias_y), global_variables.size == global_variables.uniq.size
