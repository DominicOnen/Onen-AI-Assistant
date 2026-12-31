import struct
import sys

exe_path = r'C:\Users\Dominic Onen\Desktop\Nemotron\onen\rust-core\target\debug\onen-core.exe'

with open(exe_path, 'rb') as f:
    data = f.read()

pe_offset = struct.unpack_from('<I', data, 0x3C)[0]
opt_start = pe_offset + 24

sec_start = opt_start + 240
num_sections = struct.unpack_from('<H', data, pe_offset + 6)[0]

def rva_to_offset(rva):
    for i in range(num_sections):
        sec_off = sec_start + i * 40
        virtual_addr = struct.unpack_from('<I', data, sec_off + 12)[0]
        virtual_size = struct.unpack_from('<I', data, sec_off + 8)[0]
        raw_ptr = struct.unpack_from('<I', data, sec_off + 20)[0]
        if virtual_addr <= rva < virtual_addr + virtual_size:
            return raw_ptr + (rva - virtual_addr)
    return None

import_dir_rva = 0x125a2b4
import_off = rva_to_offset(import_dir_rva)

offset = import_off
while True:
    name_rva = struct.unpack_from('<I', data, offset)[0]
    if name_rva == 0:
        break
    original_thunk_rva = struct.unpack_from('<I', data, offset + 4)[0]
    thunk_rva = struct.unpack_from('<I', data, offset + 16)[0]
    
    name_off = rva_to_offset(name_rva)
    if name_off:
        dll_name = data[name_off:].split(b'\x00')[0].decode('ascii', errors='replace')
    else:
        dll_name = 'UNKNOWN'
    sys.stdout.buffer.write(('DLL: ' + dll_name + '\n').encode('utf-8', errors='replace'))
    
    thunk_off = rva_to_offset(thunk_rva)
    if thunk_off:
        funcs = []
        for j in range(30):
            func_rva = struct.unpack_from('<Q', data, thunk_off + j * 8)[0]
            if func_rva == 0:
                break
            if func_rva & 0x8000000000000000:
                ordinal = func_rva & 0xFFFF
                funcs.append('ordinal_' + str(ordinal))
            else:
                func_off = rva_to_offset(func_rva)
                if func_off:
                    func_name = data[func_off + 2:].split(b'\x00')[0].decode('ascii', errors='replace')
                    funcs.append(func_name)
        for f in funcs:
            sys.stdout.buffer.write(('  ' + f + '\n').encode('utf-8', errors='replace'))
    
    offset += 20
