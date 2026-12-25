def t(label)
  puts "#{label}: #{yield.inspect}"
rescue Exception => e
  puts "#{label}: raised #{e.class}: #{e.message.lines.first&.chomp}"
end
require "openssl"
K = "k" * 32; IV = "i" * 12
t(:digest) { [OpenSSL::Digest::SHA256.hexdigest("abc"), OpenSSL::Digest.new("MD5").update("a").hexdigest, OpenSSL::Digest.new("SHA1").name] }
t(:hmac) { [OpenSSL::HMAC.hexdigest("SHA256", "key", "data"), OpenSSL::HMAC.new("key", "SHA1").update("da").update("ta").hexdigest] }
t(:gcm) { c = OpenSSL::Cipher.new("aes-256-gcm").encrypt; c.key = K; c.iv = IV; c.auth_data = "ad"; e = c.update("secret") + c.final; tag = c.auth_tag; d = OpenSSL::Cipher.new("aes-256-gcm").decrypt; d.key = K; d.iv = IV; d.auth_tag = tag; d.auth_data = "ad"; [e.unpack1("H*"), tag.unpack1("H*"), d.update(e) + d.final, c.key_len, c.iv_len] }
t(:gcm_bad) { d = OpenSSL::Cipher.new("aes-256-gcm").decrypt; d.key = K; d.iv = IV; d.auth_tag = "t" * 16; d.update("abc"); d.final }
t(:cbc) { c = OpenSSL::Cipher.new("aes-128-cbc").encrypt; c.key = "k" * 16; c.iv = "i" * 16; (c.update("x" * 50) + c.final).unpack1("H*") }
t(:keylen) { OpenSSL::Cipher.new("aes-128-cbc").key = "short" }
t(:nocipher) { OpenSSL::Cipher.new("nope") }
t(:pbkdf2) { OpenSSL::KDF.pbkdf2_hmac("pass", salt: "salt", iterations: 10, length: 20, hash: "SHA256").unpack1("H*") }
t(:random) { [OpenSSL::Random.random_bytes(10).bytesize, OpenSSL::Random.random_bytes(4) == OpenSSL::Random.random_bytes(4)] }
t(:bn) { a = OpenSSL::BN.new("123456789012345678901234567890"); [a * 2, a.mod_exp(3, 1000007), a.to_i, OpenSSL::BN.new(97).prime?].map(&:to_s) }
t(:secure) { [OpenSSL.fixed_length_secure_compare("a", "a"), OpenSSL.secure_compare("a", "b")] }
t(:rsa) { k = OpenSSL::PKey::RSA.new(1024); s = k.sign("SHA256", "m"); [k.public_key.verify("SHA256", s, "m"), k.public_key.verify("SHA256", s, "n"), OpenSSL::PKey.read(k.to_pem).to_pem == k.to_pem] }
t(:asn1) { OpenSSL::ASN1.decode(OpenSSL::ASN1::Sequence([OpenSSL::ASN1::Integer(5), OpenSSL::ASN1::UTF8String("x")]).to_der).value.map(&:value).map(&:to_s) }
puts "done"
