def deep(n) = n == 0 ? raise("a") : deep(n - 1)
deep(20)
