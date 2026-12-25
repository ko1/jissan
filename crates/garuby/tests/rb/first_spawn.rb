# Process.spawn before anything else of IO: Kernel's private one is no answer.
Process.spawn("true"); Process.wait; p $?.success?
