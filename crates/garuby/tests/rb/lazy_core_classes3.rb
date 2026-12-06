# A program's own constant named Time stays when a reflection call makes the lazy classes.
Time = :mine
p Object.constants.include?(:Dir)
p Time
p Object.const_get(:Time)
p defined?(Random)
