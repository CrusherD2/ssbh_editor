"""Execute the angular constraint block with math from the locally dumped SDK."""
from pathlib import Path
import struct,json,math,hashlib,random,sys
from unicorn import *
from unicorn.arm64_const import *
r=Path(sys.argv[1]);p=r/'analysis-13.0.4';b=(p/'main.relocated.bin').read_bytes();sdk=(r/'analysis-sdk-13.0.4/main.memory.bin').read_bytes()
assert hashlib.sha256(sdk[:5507408]).hexdigest()=='4a16c9c2e16fbaae2ef52387aee428957165495dd41994b1034b06bb3de97298'
assert hashlib.sha256(b[:60586672]).hexdigest()=='7fdfd9adc7b5d9817101cec34f7c49a893f7d8641e2ae4699ab3a259e8c8e56b'
base=0x20000000;u=Uc(UC_ARCH_ARM64,UC_MODE_ARM);u.mem_map(0,(len(b)+4095)&~4095);u.mem_write(0,b);u.mem_map(base,(len(sdk)+0x100000+4095)&~4095);u.mem_write(base,sdk)
symbols={s['name']:base+s['offset'] for s in json.loads((r/'analysis-sdk-13.0.4/symbols.json').read_text())}
mod=struct.unpack_from('<I',sdk,4)[0];off=mod+struct.unpack_from('<i',sdk,mod+4)[0];tags={}
while True:
 t,v=struct.unpack_from('<qQ',sdk,off);off+=16
 if not t:break
 tags[t]=v
for start,size in [(tags.get(7,0),tags.get(8,0)),(tags.get(23,0),tags.get(2,0))]:
 for off in range(start,start+size,24):
  dest,info,addend=struct.unpack_from('<QQq',sdk,off)
  if info&0xffffffff==1027:u.mem_write(base+dest,struct.pack('<Q',base+addend))
  elif info>>32:
   n=struct.unpack_from('<I',sdk,tags[6]+24*(info>>32))[0]+tags[5];name=sdk[n:sdk.index(0,n)].decode()
   if name in symbols:u.mem_write(base+dest,struct.pack('<Q',symbols[name]+addend))
for addr,name in json.loads((p/'import-relocations.json').read_text()).items():
 if name in ['sinf','cosf','atan2f','powf','sqrtf']:u.mem_write(int(addr,16),struct.pack('<Q',symbols[name]))
mem=0x10000000;u.mem_map(mem,0x10000);seg=mem;stack=mem+0x4000
f=lambda x:struct.unpack('<f',struct.pack('<f',x))[0]
bits=lambda x:struct.unpack('<I',struct.pack('<f',x))[0]
packq=lambda v:int.from_bytes(struct.pack('<4f',*v),'little')
results=[]
rng=random.Random(1304)
random_cases=[]
for _ in range(256):
 v=[rng.uniform(-1,1) for _ in range(3)];length=math.sqrt(sum(x*x for x in v));d=[f(x/length) for x in v]
 random_cases.append((d,[-.5,.5,-.4,.4]))
for d,limits in [([1.,0.,0.],[-.5,.5,-.4,.4]),([0.,1.,0.],[-.5,.5,-.4,.4]),([0.,0.,1.],[-.5,.5,-.4,.4]),([0.,-1.,0.],[-.5,.5,-.4,.4]),([.6,.8,0.],[-2.,2.,-2.,2.])]+random_cases:
 u.mem_write(seg+0x100,struct.pack('<4f',*limits));u.mem_write(seg+0xf0,struct.pack('<2f',0.,0.));u.mem_write(stack+0x550,struct.pack('<4f',1/60,0,0,0))
 for reg,v in [(UC_ARM64_REG_SP,stack),(UC_ARM64_REG_X24,seg),(UC_ARM64_REG_Q1,packq([*d,0.])),(UC_ARM64_REG_Q6,packq([*d,0.])),(UC_ARM64_REG_S17,bits(1.)),(UC_ARM64_REG_Q30,0)]:u.reg_write(reg,v)
 try:u.emu_start(0x36957f0,0x36959d8,count=10000)
 except UcError as error:raise RuntimeError(f'PC {u.reg_read(UC_ARM64_REG_PC):x}: {error}')
 assert u.reg_read(UC_ARM64_REG_PC)==0x36959d8
 out=struct.unpack('<4f',u.reg_read(UC_ARM64_REG_Q6).to_bytes(16,'little'));results.append(dict(direction=d,limits=limits,output=out))
(p/'angular-probes.json').write_text(json.dumps(results,indent=2))

max_error=0.
for case in results:
 x,y,z=case['direction'];loz,hiz,loy,hiy=case['limits'];perp=math.sqrt(y*y+z*z)
 if perp<=1e-5:expected=[x,y,z]
 else:
  theta=math.atan2(math.sqrt(max(1-x*x,0)),x)
  az=max(loz,min(hiz,theta*y/perp));ay=max(loy,min(hiy,theta*z/perp));angle=math.sqrt(az*az+ay*ay)
  expected=[math.cos(angle),math.sin(angle)*az/angle if angle else 0.,math.sin(angle)*ay/angle if angle else 0.]
 error=max(abs(a-b) for a,b in zip(expected,case['output']))
 max_error=max(max_error,error)
 assert error<2e-6,(case,error)
report={'cases':len(results),'max_absolute_error_against_double_precision_geometric_formula':max_error,'math_provider':'Original local SDK ARM64 exports, not host math','limitation':'Controlled local-direction inputs, zero angular attenuation fields, one constraint branch only; geometric comparison is tolerance-based, not bit-exact port validation.'}
(p/'angular-probe-report.json').write_text(json.dumps(report,indent=2));print(json.dumps(report,indent=2))

