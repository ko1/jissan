class JSelf; def to_ary; [self]; end; end; begin; p [JSelf.new].join(","); rescue Exception => e; p [e.class, e.message[0,60]]; end
