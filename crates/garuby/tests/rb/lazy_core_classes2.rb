p defined?(::Random)
class Time
  def mine = :mine
end
p Time.at(0).mine
p Object.const_get(:Dir).class
