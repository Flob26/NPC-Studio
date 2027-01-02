#!/usr/bin/env python3
"""Independent check of a saved NPC Studio mod. Shares no code with the program.
check.py <game Data> <instance> <profile> <saved mod folder> [expect.json]
OFF=1: mods that the saved mod needs may be switched off; their people only have to be there still.
expect.json: {"in": ["plugin|id", ...], "out": [...]}  (ids as 6 hex digits, lower case plugin names)"""
import sys, os, struct, zlib, json, collections, math
data, inst, prof, out = sys.argv[1:5]
expect = json.load(open(sys.argv[5])) if len(sys.argv) > 5 else {}
OURS = os.environ.get('PLUGIN', 'NPC Studio.esp').lower(); OFF = os.environ.get('OFF') == '1'
bad = []; notes = collections.Counter()
def err(who, w): bad.append((who, w))
def lines(p):
    try: return [l.strip() for l in open(p, encoding='utf-8-sig', errors='replace') if l.strip() and not l.startswith('#')]
    except FileNotFoundError: return []
# ---- files ----
mods = [os.path.join(inst, 'overwrite')] + [os.path.join(inst, 'mods', l[1:]) for l in lines(f'{inst}/profiles/{prof}/modlist.txt') if l.startswith('+')]
roots = mods + [data]                      # highest first, without ours
def index(r):
    m = {}
    for top in os.listdir(r) if os.path.isdir(r) else []:
        p = os.path.join(r, top)
        if os.path.isdir(p):
            for d, _, fs in os.walk(p, followlinks=True):
                for f in fs: q = os.path.join(d, f); m[os.path.relpath(q, r).replace('/', '\\').lower()] = q
        else: m[top.lower()] = p
    return m
idx = [index(r) for r in roots]; mine = index(out)
def loose(f):
    f = f.lower()
    for m in idx:
        if f in m: return m[f]
def bsa_names(p):
    d = open(p, 'rb').read(36); assert d[:4] == b'BSA\0', p
    ver, off, fl, nd, nf, ld, lf = struct.unpack('<7I', d[4:32]); f = open(p, 'rb'); f.seek(off)
    fold = [struct.unpack('<QIIQ' if ver == 105 else '<QII', f.read(24 if ver == 105 else 16)) for _ in range(nd)]; dirs = []
    for x in fold: n = f.read(1)[0]; nm = f.read(n)[:-1].decode('cp1252').lower(); f.read(16 * x[1]); dirs += [nm] * x[1]
    names = f.read(lf).split(b'\0'); return {a + '\\' + b.decode('cp1252').lower() for a, b in zip(dirs, names)}
arch = set()
for m in idx:
    for f, p in m.items():
        if f.endswith('.bsa') and '\\' not in f: arch |= bsa_names(p)
def exists(f): f = f.lower().replace('/', '\\'); return f in mine or loose(f) is not None or f in arch
# ---- plugins ----
class Plug: pass
def zstr(b): return b.split(b'\0')[0].decode('cp1252')
def subs(d):
    o = 0; big = None; r = []
    while o < len(d):
        t = d[o:o+4]; n = struct.unpack_from('<H', d, o+4)[0]; o += 6
        if t == b'XXXX': big = struct.unpack_from('<I', d, o)[0]; o += n; continue
        if big is not None: n = big; big = None
        r.append((t.decode('latin1'), d[o:o+n])); o += n
    assert o == len(d), 'sub-records run over'; return r
WANT = {b'NPC_', b'HDPT', b'RACE', b'CLFM', b'TXST', b'ARMO', b'OTFT'}
def load(name, path, strict=False):
    d = open(path, 'rb').read(); p = Plug(); p.name = name.lower(); p.d = d; assert d[:4] == b'TES4'
    n, fl = struct.unpack_from('<II', d, 4); p.flags = fl; h = subs(d[24:24+n]); p.masters = [zstr(b).lower() for t, b in h if t == 'MAST']; p.head = h; p.recs = {}; o = 24 + n; p.count = 0; p.types = set()
    while o < len(d):
        assert d[o:o+4] == b'GRUP', name; size = struct.unpack_from('<I', d, o+4)[0]; lab = d[o+8:o+12]; p.types.add(lab); end = o + size
        if strict: assert end <= len(d), 'group too long'; p.count += 1
        if lab in WANT:
            q = o + 24
            while q < end:
                t = d[q:q+4]; s, f, fid = struct.unpack_from('<III', d, q+4)
                if t == b'GRUP': q += s; continue
                k = p.key(fid) if hasattr(p, 'key') else key(p, fid); assert k not in p.recs or not strict, f'{k} twice'; p.recs[k] = (t.decode(), q, s, f); q += 24 + s; p.count += 1
            if strict: assert q == end, 'records do not fill the group'
        o = end
    return p
def key(p, fid):
    i = fid >> 24; return ((p.masters[i] if i < len(p.masters) else p.name), fid & 0xffffff)
def body(p, k):
    t, q, s, f = p.recs[k]; b = p.d[q+24:q+24+s]
    return zlib.decompress(b[4:]) if f & 0x40000 else b
order = []; act = {l[1:].lower() for l in lines(f'{inst}/profiles/{prof}/plugins.txt') if l.startswith('*')} | {l.lower() for l in lines(os.path.join(data, '..', 'Skyrim.ccc'))} | {'skyrim.esm', 'update.esm', 'dawnguard.esm', 'hearthfires.esm', 'dragonborn.esm'}
for l in lines(f'{inst}/profiles/{prof}/loadorder.txt'):
    if l.lower() in act and l.lower() != OURS and l.lower() not in order and loose(l): order.append(l.lower())
plugs = [load(n, loose(n)) for n in order]; win = {}; byname = {p.name: p for p in plugs}; hist = collections.defaultdict(list)
for p in plugs:
    for k in p.recs: win[k] = p; hist[k].append(p)
strings = {}
def strs(p):
    if p.name in strings: return strings[p.name]
    f = loose(f'strings\\{p.name[:-4]}_english.strings'); m = {}
    if f:
        d = open(f, 'rb').read(); n = struct.unpack_from('<I', d)[0]
        for i in range(n): a, b = struct.unpack_from('<II', d, 8 + i*8); q = 8 + n*8 + b; m[a] = d[q:d.index(b'\0', q)]
    strings[p.name] = m; return m
# ---- records ----
ID1 = set('SNAM INAM VTCK TPLT RNAM SPLO WNAM ANAM ATKR SPOR OCOR GWOR ECOR PRKR CNTO PKID CNAM PNAM HCLF ZNAM GNAM CSCR DOFT SOFT DPLT CRIF FTST CSDI'.split())
LOOK = set('PNAM HCLF QNAM NAM9 NAMA TINI TINC TINV TIAS FTST WNAM NAM7'.split())
def vmad_ids(b):
    ver, fmt, n = struct.unpack_from('<hhH', b); o = 6; at = []
    def st(o): return o + 2 + struct.unpack_from('<H', b, o)[0]
    def val(o, t):
        if t == 1: at.append(o + (4 if fmt == 2 else 0)); return o + 8
        if t == 2: return st(o)
        return o + {3: 4, 4: 4, 5: 1}[t]
    for _ in range(n):
        o = st(o) + 1; c = struct.unpack_from('<H', b, o)[0]; o += 2
        for _ in range(c):
            o = st(o); t = b[o]; o += 2
            if t > 10:
                m = struct.unpack_from('<I', b, o)[0]; o += 4
                for _ in range(m): o = val(o, t - 10)
            else: o = val(o, t)
    assert o == len(b); return at
def plain(p, t, b):
    """A field with its ids turned into names."""
    at = []
    if t in ID1 and len(b) >= 4: at = [0]
    elif t == 'KWDA': at = list(range(0, len(b), 4))
    elif t == 'VMAD': at = vmad_ids(b)
    elif t == 'ATKD': at = [8, 28]
    elif t == 'COED': at = [0]
    ids = []; c = bytearray(b)
    for o in at:
        i = struct.unpack_from('<I', b, o)[0]
        if i in (0, 0xffffffff): continue
        if p.name == OURS and i >> 24 >= len(p.masters) + (t == 'DOFT'): err('?', f'{t} points past the master list')
        ids.append((o, key(p, i))); c[o:o+4] = b'\0\0\0\0'
    if t in ('FULL', 'SHRT') and p.flags & 0x80 and len(b) == 4: c = strs(p).get(struct.unpack('<I', b)[0], b'?') + b'\0'
    return t, bytes(c), tuple(ids)
def part(k):
    p = win.get(k)
    if not p or p.recs[k][0] != 'HDPT': return None
    s = subs(body(p, k)); g = lambda t: next((b for a, b in s if a == t), b''); h = Plug(); h.edid = zstr(g('EDID')); h.model = zstr(g('MODL')); h.kind = struct.unpack('<I', g('PNAM'))[0] if g('PNAM') else 0; h.extra = [key(p, struct.unpack('<I', b)[0]) for a, b in s if a == 'HNAM']; h.flags = g('DATA')[0] if g('DATA') else 0; return h
def race_parts(k, female):
    p = win[k]; sex = None; on = False; v = []
    for t, b in subs(body(p, k)):
        if t == 'NAM0': on = True; sex = None
        elif on and t == 'MNAM': sex = 0
        elif on and t == 'FNAM': sex = 1
        elif on and t == 'HEAD' and sex == int(female): v.append(key(p, struct.unpack('<I', b)[0]))
    return v
def wanted(ks, race, female):
    v = {}; kinds = set()
    def add(k, d=0):
        h = part(k)
        if h is None: return
        if k in v or d > 8: return
        v[k] = h
        for e in h.extra: add(e, d + 1)
    for k in ks:
        h = part(k)
        if h is None: yield k, None; continue
        kinds.add(h.kind); add(k)
    for k in race_parts(race, female):
        h = part(k)
        if h and (h.kind == 0 or h.kind not in kinds): add(k)      # pieces of no kind, such as the mouth, always come along
    yield from v.items()
# ---- meshes ----
def nif(d):
    e = d.index(b'\n') + 1; ver, en, uv, nb, bs = struct.unpack_from('<IBIII', d, e); o = e + 17; assert ver == 0x14020007 and uv == 12 and bs == 100, (hex(ver), uv, bs)
    for _ in range(3): o += 1 + d[o]
    nt = struct.unpack_from('<H', d, o)[0]; o += 2; types = []
    for _ in range(nt): n = struct.unpack_from('<I', d, o)[0]; types.append(d[o+4:o+4+n].decode()); o += 4 + n
    ti = struct.unpack_from(f'<{nb}H', d, o); o += 2*nb; sz = struct.unpack_from(f'<{nb}I', d, o); o += 4*nb; ns, mx = struct.unpack_from('<II', d, o); o += 8; st = []
    for _ in range(ns): n = struct.unpack_from('<I', d, o)[0]; assert n <= mx; st.append(d[o+4:o+4+n].decode('cp1252')); o += 4 + n
    ng = struct.unpack_from('<I', d, o)[0]; o += 4 + 4*ng; bl = []
    for t, s in zip(ti, sz): bl.append((types[t & 0x7fff], d[o:o+s])); o += s
    nr = struct.unpack_from('<I', d, o)[0]; roots = struct.unpack_from(f'<{nr}i', d, o+4); assert o + 4 + 4*nr == len(d), 'file length'
    shapes = []; I = lambda b, o: struct.unpack_from('<i', b, o)[0]
    for i, (t, b) in enumerate(bl):
        if t not in ('BSDynamicTriShape', 'BSTriShape', 'NiTriShape', 'BSSubIndexTriShape'): continue
        name = st[I(b, 0)]; ne = I(b, 4); q = 8 + 4*ne + 4; fl = struct.unpack_from('<I', b, q)[0]; q += 4 + 12 + 36 + 4 + 4
        assert t != 'NiTriShape', 'old shape'
        q += 16; skin, sh, al = struct.unpack_from('<iii', b, q); q += 12; desc, tris, nv, ds = struct.unpack_from('<QHHI', b, q); 
        if sh < 0 and any(w in name.lower() for w in ('virtual', 'unbp', 'unpb')): # collision helpers of physics hair, without a shader in the hair mod's file too
            shapes.append((name, -1, [], 1, bool(fl & 1), fl, None, 0.0)); continue
        assert sh >= 0 and bl[sh][0] == 'BSLightingShaderProperty', name; b2 = bl[sh][1]
        # type(4) name(4) extra(n) controller(4) flags1 flags2 uv offs(8) scale(8) texset
        kind = I(b2, 0); ne = I(b2, 8); q2 = 12 + 4*ne + 4 + 8 + 16; tx = I(b2, q2); tb = bl[tx][1]; assert bl[tx][0] == 'BSShaderTextureSet'; n = I(tb, 0); p = 4; tex = []
        for _ in range(n): l = I(tb, p); tex.append(tb[p+4:p+4+l].rstrip(b'\0').decode('cp1252')); p += 4 + l
        assert skin >= 0, name + ' has no skin'; sk = bl[skin][1]; pt = I(sk, 4); assert bl[pt][0] == 'NiSkinPartition', name; np, dsz, vsz = struct.unpack_from('<III', bl[pt][1]); assert np > 0 and dsz > 0 and dsz % vsz == 0, name + ' is empty'; nv = dsz // vsz
        nb_ = I(sk, 12); bones = struct.unpack_from(f'<{nb_}i', sk, 16); assert nb_ > 0 and all(0 <= x < nb and 'Node' in bl[x][0] for x in bones), name + ' bones'
        # first partition: vertices and triangles, and no triangle past the last vertex
        if t == 'BSDynamicTriShape': dyn = I(b, q + 16 + ds + 4 if ds else q + 20) ; assert dyn == nv * 16, f'{name}: {dyn} bytes for {nv} moving vertices'; v3 = struct.unpack_from(f'<{nv*4}f', b, (q + 16 + ds + 4 if ds else q + 20) + 4); assert all(x == x and abs(x) < 1000 for x in v3), name + ' has odd positions'
        # numbers in the shader: colors, shine, tint
        F = lambda b, o, n: struct.unpack_from(f'<{n}f', b, o); p2 = q2 + 4; assert all(math.isfinite(x) for x in F(b2, p2, 4) + F(b2, p2 + 20, 9)), name + ' shader numbers'; tint = F(b2, p2 + 56, 3) if kind in (5, 6) else None
        assert tint is None or all(0 <= x <= 4 for x in tint), f'{name} tint {tint}'
        # where the shape is, and the ball around it: too small and the game stops drawing it at the edge of the screen
        ball = F(b, q - 12 - 16, 4); assert all(math.isfinite(x) for x in F(b, 8 + 4*I(b, 4) + 8, 13)) and all(math.isfinite(x) and abs(x) < 1000 for x in ball) and ball[3] >= 0, f'{name} ball {ball}' # the exporter of the Creation Kit leaves it at 0 for hair of some mods; those faces work
        out = 0.0
        if t == 'BSDynamicTriShape': out = max(math.dist(v3[i*4:i*4+3], ball[:3]) for i in range(nv)) - ball[3] if ball[3] else 0.0
        # bones: skin data, and the parts the graphics card draws
        sd = bl[sk and I(sk, 0)]; assert sd[0] == 'NiSkinData', name; sd = sd[1]; assert I(sd, 52) == nb_, f'{name} {I(sd, 52)} bones of {nb_}'; o3 = 57
        for _ in range(nb_): v = F(sd, o3, 17); assert all(math.isfinite(x) for x in v) and v[12] > 0 and v[16] >= 0, name + ' bone numbers'; n = struct.unpack_from('<H', sd, o3 + 68)[0]; o3 += 70 + (6 * n if sd[56] else 0)
        assert o3 == len(sd), name + ' skin data length'
        pb = bl[pt][1]; vd = struct.unpack_from('<Q', pb, 12)[0]; assert (vd & 15) * 4 == vsz and dsz // vsz == nv, f'{name}: {dsz // vsz} drawn of {nv} vertices'; at = (vd >> 28 & 15) * 4; assert vd >> 44 & 0x40, name + ' has no weights'
        far = 0
        for i in range(nv): w = struct.unpack_from('<4e4B', pb, 20 + i*vsz + at); assert all(math.isfinite(x) and -0.01 <= x <= 1.01 for x in w[:4]) and abs(sum(w[:4]) - 1) < 0.05, f'{name} weights {w}'; far = max(far, *[x for x, y in zip(w[4:], w[:4]) if y > 0])
        assert far < nb_, name + ' weight on a bone that is not there'
        o3 = 20 + dsz; tr = 0; used = set()
        for _ in range(np):
            pv, pn, pbn, ps_, pw = struct.unpack_from('<5H', pb, o3); o3 += 10; pbs = struct.unpack_from(f'<{pbn}H', pb, o3); o3 += 2*pbn; assert all(x < nb_ for x in pbs) and ps_ == 0, name + ' part bones'
            mp_ = range(pv)
            if pb[o3]: mp_ = struct.unpack_from(f'<{pv}H', pb, o3 + 1); o3 += 2*pv
            o3 += 1; assert all(x < nv for x in mp_), name + ' part vertices'
            o3 += 1 + (4*pv*pw if pb[o3] else 0); hf = pb[o3]; o3 += 1; t1 = struct.unpack_from(f'<{3*pn}H', pb, o3) if hf else (); o3 += 6*pn if hf else 0
            o3 += 1 + (pv*pw if pb[o3] else 0); o3 += 2; assert struct.unpack_from('<Q', pb, o3)[0] == vd, name + ' part layout'; o3 += 8; t2 = struct.unpack_from(f'<{3*pn}H', pb, o3); o3 += 6*pn
            assert all(x < nv for x in t1) and all(x < nv for x in t2) and t1 in ((), t2), name + ' triangle past the last vertex'; tr += pn; used |= set(t2)
        assert o3 == len(pb) and tr > 0, f'{name} partition length {o3} of {len(pb)}'
        if bl[skin][0] == 'BSDismemberSkinInstance': assert I(sk, 16 + 4*nb_) >= np, f'{name} {I(sk, 16 + 4*nb_)} body parts for {np} pieces'
        shapes.append((name, kind, tex, nv, bool(fl & 1), fl, tint, out))
    # every shape must hang on the tree
    seen = set(); todo = list(roots)
    while todo:
        i = todo.pop()
        if i < 0 or i in seen: continue
        seen.add(i); t, b = bl[i]
        if 'Node' in t: ne = I(b, 4); q = 8 + 4*ne + 4 + 4 + 12 + 36 + 4 + 4; c = I(b, q); todo += struct.unpack_from(f'<{c}i', b, q+4)
    n = sum(1 for i in seen if 'TriShape' in bl[i][0]); assert n == len(shapes), f'{len(shapes) - n} shapes not on the tree'
    return shapes
def tex(p): p = p.lower().replace('/', '\\').lstrip('\\'); i = p.find('textures\\'); return p[i:] if i >= 0 else 'textures\\' + p
def dds_ok(d):
    if d[:4] != b'DDS ': return 'no texture'
    h, w = struct.unpack_from('<II', d, 12); m = struct.unpack_from('<I', d, 28)[0]; f = d[84:88]; bpp = {b'DXT1': 8, b'DXT5': 16, b'DX10': 16}.get(f); off = 148 if f == b'DX10' else 128
    if f == b'DX10' and struct.unpack_from('<I', d, 128)[0] in (70, 71, 72): bpp = 8
    if bpp is None: return None
    n = sum(max(1, (w >> i) + 3 >> 2) * max(1, (h >> i) + 3 >> 2) * bpp for i in range(max(m, 1))); return None if len(d) >= off + n else f'cut off {w}x{h} mips {m}: {len(d)} of {off+n}'
# ---- go ----
esp = mine.get(OURS); me = load(OURS, esp, True) if esp else None; label = lambda k: f'{k[0]}|{k[1]:06x}'
if me:
    if me.types - {b'NPC_', b'OTFT'}: err('plugin', f'other groups {me.types}')
    if not me.flags & 0x200: err('plugin', 'not light')
    hd = dict(me.head)['HEDR']; n = struct.unpack_from('<I', hd, 4)[0]
    if n != me.count: err('plugin', f'header says {n} records, has {me.count}')
    pos = [order.index(m) if m in order else -1 for m in me.masters]
    for m, i in zip(me.masters, pos):
        if i < 0 and not OFF: err('plugin', f'master {m} is not switched on')
    pos = [i for i in pos if i >= 0]
    if pos != sorted(pos): err('plugin', 'masters out of order')
    if len(set(me.masters)) != len(me.masters): err('plugin', 'a master twice')
FG, FT = 'meshes\\actors\\character\\facegendata\\facegeom\\', 'textures\\actors\\character\\facegendata\\facetint\\'
keep = 'npc studio\\originals\\'; good = 0; names = {}
used = set(); own = {}; given = collections.Counter()
# outfits of our own: a light plugin's number, a name that says so, and only armor that exists
for k in sorted(me.recs) if me else []:
    if me.recs[k][0] != 'OTFT': continue
    s = subs(body(me, k)); own[k] = v = [key(me, i[0]) for t, b in s if t == 'INAM' for i in struct.iter_unpack('<I', b)]
    if k[0] != OURS or not 0x800 <= k[1] <= 0xfff: err(label(k), 'an outfit that is not ours, or a number a light plugin can not have')
    if [t for t, _ in s] not in (['EDID', 'INAM'], ['EDID']) or not zstr(s[0][1]).startswith('NPCStudio_Outfit_'): err(label(k), 'an odd outfit')
    for i in v:
        used.add(i[0])
        if i not in win and OFF: continue
        if i not in win or win[i].recs[i][0] != 'ARMO': err(label(k), f'{i} is no armor')
    if len(set(v)) != len(v): err(label(k), 'the same thing twice')
if me and own and struct.unpack_from('<I', hd, 8)[0] <= max(k[1] for k in own): err('plugin', 'next number is taken')
for k in sorted(me.recs) if me else []:
    who = label(k); n0 = len(bad)
    try:
        if me.recs[k][0] == 'OTFT': continue
        if k[0] == OURS: err(who, 'a new record instead of a change'); continue
        base = win.get(k)
        if not base and OFF and k[0] not in order: notes['kept while the mod is off'] += 1; good += 1; continue
        if not base: err(who, 'nobody else has this person'); continue
        A = [plain(base, t, b) for t, b in subs(body(base, k))]; B = [plain(me, t, b) for t, b in subs(body(me, k))]; names[who] = next((b[:-1].decode('cp1252', 'replace') for t, b, _ in B if t == 'FULL'), '');
        for t, _, ids in B:
            for _, i in ids: used.add(i[0])
        used.add(k[0]); d = next((i[0][1] for t, _, i in B if t == 'DOFT' and i), None)
        if d and d[0] == OURS:
            given[d] += 1; notes['in clothes that were picked'] += 1
            if d not in own: err(who, f'outfit {d} is not there')
            if sum(t == 'DOFT' for t, _, _ in B) != 1: err(who, 'two outfits')
            A = [x for x in A if x[0] != 'DOFT']; B0 = [x for x in B if x[0] != 'DOFT']
        else: B0 = B
        a, b = [x for x in A if x[0] not in LOOK], [x for x in B0 if x[0] not in LOOK]
        if base.flags & 0x80 and not strs(base): a, b = [x for x in a if x[0] not in ('FULL', 'SHRT')], [x for x in b if x[0] not in ('FULL', 'SHRT')]; notes['names not compared: their words are in an archive'] += 1
        if a != b: err(who, 'other fields changed: ' + ', '.join(sorted({x[0] for x in set(a) ^ set(b)}) or ['order']))
        fa, fb = base.recs[k][3] & ~0x40000, me.recs[k][3]
        if fa != fb: err(who, f'flags {fa:x} became {fb:x}')
        g = {}
        for t, b_, i in B: g.setdefault(t, []).append((b_, i))
        for t in ('NAM9', 'NAMA', 'QNAM', 'NAM7', 'HCLF', 'FTST', 'WNAM', 'RNAM'):
            if len(g.get(t, [])) > 1: err(who, f'{t} more than once')
        if len(g.get('NAM7', [])) != 1: err(who, 'no weight')
        ln = {t: len(g.get(t, [])) for t in ('TINI', 'TINC', 'TINV', 'TIAS')}
        if len(set(ln.values())) > 1: err(who, f'skin layers incomplete {ln}')
        ti = [x[0] for x in g.get('TINI', [])]
        if len(set(ti)) != len(ti): notes['a skin layer twice'] += 1
        if 'NAM9' in g:
            v = struct.unpack('<19f', g['NAM9'][0][0])
            if any(x != x for x in v[:18]) or any(1.5 < abs(x) < 1e6 for x in v[:18]): err(who, f'odd shape values {v}')
        for t, b_, i in B:
            if t in ('PNAM', 'HCLF', 'FTST', 'WNAM') and i and i[0][1] not in win and i[0][1][0] in byname and t == 'PNAM': err(who, f'head part {i} does not exist')
        ps = [i[0][1] for _, i in g.get('PNAM', []) if i]
        dup = any(len(v) != len(set(v)) for v in [[key(pp, struct.unpack('<I', b)[0]) for t, b in subs(body(pp, k)) if t == 'PNAM'] for pp in hist[k]])
        if len(set(ps)) != len(ps) and not dup: err(who, 'the same head part twice')
        acbs = g['ACBS'][0][0]; female = bool(struct.unpack_from('<I', acbs)[0] & 1); race = g['RNAM'][0][1][0][1]
        rel = f'{k[0]}\\{k[1]:08x}'; mf, tf = FG + rel + '.nif', FT + rel + '.dds'
        if mf not in mine: err(who, 'no face mesh'); continue
        sh = nif(open(mine[mf], 'rb').read()); have = [s[0].lower() for s in sh]
        if len(set(have)) != len(have): err(who, 'a shape twice')
        want = {}
        for q, h in wanted(ps, race, female):
            if h is None: err(who, f'head part {q} missing'); continue
            if h.model: want[h.edid.lower()] = h
        kinds = collections.Counter(part(q).kind for q in ps if part(q) and not part(q).flags & 8)
        for kd, n in kinds.items():
            if kd in (1, 2, 3, 4, 6) and n > 1: err(who, f'{n} main parts of kind {kd}')
        lost, more = set(want) - set(have), {s[0].lower() for s in sh if not s[4]} - set(want)
        if lost or more:
            # small extra pieces (a hairline, a gash) that the untouched face file has or lacks in the same way stay as the author of that face made them; a whole hair, beard, brow, eye or head never does
            old = []
            for m in {x.get(mf) for x in idx} | {mine.get(keep + mf)}:
                try: old += [{s[0].lower() for s in nif(open(m, 'rb').read())}] if m else []
                except AssertionError: pass
            fine = all(want[l].flags & 8 for l in lost) and any(more <= o and not lost & o for o in old)
            if fine: notes.update(['an extra piece differs, as in the untouched face'])
            else: err(who, f'record without shape {sorted(lost)}, shape without record {sorted(more)}')
        # the exporter of the Creation Kit writes the color twice as bright as the record has it (true of the faces in the game and in mods).
        # the color in the hair of the face file against the color of the record; a hair that was not recolored keeps what the author of the face gave it
        hc = g.get('HCLF', [(0, ())])[0][1]; hc = hc[0][1] if hc else None
        if hc in win and win[hc].recs[hc][0] == 'CLFM':
            c = next(b for t, b in subs(body(win[hc], hc)) if t == 'CNAM'); c = [x / 127.5 for x in c[:3]]; near = lambda a, b: all(abs(x - y) < 0.02 for x, y in zip(a, b)); kept = []
            for m in {x.get(mf) for x in idx} | {mine.get(keep + mf)}:
                try: kept += [s[6] for s in nif(open(m, 'rb').read()) if s[1] == 6] if m else []
                except AssertionError: pass
            for s in sh:
                if s[1] == 6 and not near(s[6], c): (notes.update(['hair keeps the color of the untouched face']) if any(near(s[6], x) for x in kept) else err(who, f'{s[0]} has the color {[round(x, 2) for x in s[6]]}, the record says {[round(x, 2) for x in c]}'))
        for s in sh:
            if s[7] > 1: err(who, f'{s[0]} reaches {s[7]:.1f} out of the ball around it')
        face = [s for s in sh if s[1] == 4]
        if not face: err(who, 'no face shape')
        for s in sh:
            for i, t in enumerate(s[2]):
                if t and not exists(tex(t)):
                    if 'facetint' in t.lower(): notes['skin named in the mesh is not there'] += i == 6 and s[1] == 4
                    else: notes['texture not here: ' + tex(t)] += 1
        if not exists(tf): err(who, 'no skin file')
        elif tf in mine:
            x = dds_ok(open(mine[tf], 'rb').read())
            if x: err(who, 'skin ' + x)
        if len(bad) == n0: good += 1
    except (AssertionError, struct.error, IndexError, KeyError) as e: err(who, f'{type(e).__name__} {e}')
inside = {label(k) for k, r in me.recs.items() if r[0] == 'NPC_'} if me else set()
if me:
    for m in me.masters:
        if m not in used: notes[f'master {m} not used'] += 1
# files that belong to nobody
def owner(f):
    for pre in (FG, FT):
        if f.startswith(pre): p, i = f[len(pre):].rsplit('\\', 1); return f'{p}|{i.split(".")[0][2:]}'
for f in mine:
    g = f[len(keep):] if f.startswith(keep) else f; o = owner(g)
    if o:
        if o not in inside: err(o, 'left over: ' + f)
    elif f != OURS and not f.startswith(('npc studio\\chosen', 'npc studio\\last good', 'npc studio\\tattoos.txt')): err('folder', 'unknown file ' + f)
ch = []
if 'npc studio\\chosen faces.txt' in mine:
    for l in lines(mine['npc studio\\chosen faces.txt']):
        v = [x.strip() for x in l.split('|')]; o = f'{v[0].lower()}|{v[1].lower()}'; ch.append(o)
        if o not in inside: err(o, 'on the list of chosen faces but not in the plugin')
for w in expect.get('in', []):
    if w not in inside: err(w, 'should be in the plugin')
for w in inside - set(expect.get('in', [])) if 'in' in expect else []: err(w, 'should not be in the plugin')
if 'chosen' in expect and set(ch) != set(expect['chosen']): err('list', f'chosen faces differ: {sorted(set(ch) ^ set(expect["chosen"]))[:6]}')
print(f'{len(inside)} people, {good} right, {len(ch)} with a chosen face, {len(me.masters) if me else 0} masters, {len(bad)} problems')
for w, t in bad[:int(os.environ.get("MAX", "25"))]: print('  BAD', w, names.get(w, ''), '-', t)
for t, n in notes.most_common(int(os.environ.get("NOTED", "0"))): print('  note', n, t)
sys.exit(1 if bad else 0)
