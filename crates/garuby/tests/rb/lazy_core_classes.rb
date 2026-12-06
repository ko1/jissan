# Time, Dir and Random are made at their first reference, not at startup.
p defined?(Time)
p Object.const_defined?(:Dir)
p Object.constants.include?(:Random)
class Dir
  def self.mine = :mine
end
p Dir.mine
p Time.now.class
p Random.urandom(2).bytesize
