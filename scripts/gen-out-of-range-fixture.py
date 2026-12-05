# Derives out-of-range-time.evtx from new-user-security.evtx: patches the record-header FILETIME of records 1 and 2
# (offset 16 of each record in chunk 0) and recomputes the chunk events CRC (chunk+52) and header CRC (chunk+124).
import struct,zlib,sys,datetime
b=bytearray(open(sys.argv[1],'rb').read())
c=4096; o=c+512
before=1000
after=int((datetime.datetime(2300,1,1)-datetime.datetime(1601,1,1)).total_seconds())*10_000_000
for ts in (before,after):
    size=struct.unpack_from('<I',b,o+4)[0]
    struct.pack_into('<Q',b,o+16,ts); o+=size
freeoff=struct.unpack_from('<I',b,c+48)[0]
struct.pack_into('<I',b,c+52,zlib.crc32(bytes(b[c+512:c+freeoff]))&0xffffffff)
struct.pack_into('<I',b,c+124,zlib.crc32(bytes(b[c:c+120])+bytes(b[c+128:c+512]))&0xffffffff)
open(sys.argv[2],'wb').write(b)
