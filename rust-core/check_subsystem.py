import struct

exe_path = r'C:\Users\Dominic Onen\Desktop\Nemotron\onen\rust-core\target\debug\onen-core.exe'

with open(exe_path, 'rb') as f:
    data = f.read()

pe_offset = struct.unpack_from('<I', data, 0x3C)[0]
opt_start = pe_offset + 24

# For PE32+:
# Subsystem is at offset 68 from optional header start
subsystem = struct.unpack_from('<H', data, opt_start + 68)[0]
subsystem_names = {1: 'NATIVE', 2: 'WINDOWS_GUI', 3: 'WINDOWS_CUI', 5: 'OS2_CUI', 7: 'POSIX_CUI', 9: 'WINDOWS_CE_GUI'}
print('Subsystem:', subsystem, '(' + subsystem_names.get(subsystem, 'UNKNOWN') + ')')

# Check DllCharacteristics
dll_chars = struct.unpack_from('<H', data, opt_start + 74)[0]
print('DllCharacteristics:', hex(dll_chars))
