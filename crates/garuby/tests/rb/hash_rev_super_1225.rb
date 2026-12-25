class I0; def hash = super; end
p((I0.new.hash.class rescue $!.class))
