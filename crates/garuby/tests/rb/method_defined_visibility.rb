class A
  def pub; end
  def pro; end
  def pri; end
  protected :pro
  private :pri
  def undefd; end
  undef_method :undefd
end
class B < A
  def own; end
  public :pri
  private :pub
end
[A, B].each do |k|
  %i[pub pro pri own undefd nope].each do |m|
    puts "#{k} #{m} #{k.public_method_defined?(m)} #{k.protected_method_defined?(m)} #{k.private_method_defined?(m)}"
    puts "#{k} #{m} #{k.public_method_defined?(m, false)} #{k.protected_method_defined?(m, false)} #{k.private_method_defined?(m, false)}"
  end
end
p A.private_method_defined?("pri")
p Object.private_method_defined?(:puts)
p Kernel.private_method_defined?(:puts, false)
begin; A.private_method_defined?; rescue ArgumentError => e; puts e.message; end
begin; A.public_method_defined?(1); rescue TypeError => e; puts e.message; end
