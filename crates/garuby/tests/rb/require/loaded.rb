# Read by ../require.rb with load: run every time.
$loaded = ($loaded || 0) + 1
loaded_local = $loaded
p [:loaded, loaded_local, File.basename(__FILE__)]
