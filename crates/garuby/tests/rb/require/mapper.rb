# Optcarrot's rom.rb reads its mappers in the class body of ROM, which they subclass.
p self
module M
  class X < R
    DB[1] = self
  end
end
class InClass
end
