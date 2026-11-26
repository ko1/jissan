class AppError < StandardError
end

def work
  raise AppError
end

def wrapper
  work
rescue AppError => e
  p :caught
  raise e
ensure
  p :ensure
end

wrapper
