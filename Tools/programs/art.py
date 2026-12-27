#!/usr/bin/env python3
"""Draws the pictures for the programs that come with MacBoy, as rows of pixels for its assembler.

    Tools/programs/art.py      writes resources/programs/lib/{hello,kite,pollen}.inc
"""
import math, os, re
LIB = os.path.join(os.path.dirname(os.path.abspath(__file__)), '../../resources/programs/lib/')

def rows(w, h, dot):
    return ''.join('        tile    "' + ''.join('.123'[dot(x, y)] for x in range(w)) + '"\n' for y in range(h))
def tall(w, h, dot):
    """For sprites of 8 by 16: each column of tiles, from the top down."""
    return ''.join(rows(8, 16, lambda x, y: dot(cx * 8 + x, cy * 16 + y)) for cy in range(h // 16) for cx in range(w // 8))
def part(name, text, note=''):
    return f'{name}::{" ; " + note if note else ""}\n{text}'
BAYER = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]]
def shade(v, n, x, y):
    """0 to 1 as one of n shades, with dots where it's in between."""
    v = max(0, min(.9999, v)) * (n - 1)
    return min(n - 1, int(v) + (v % 1 > (BAYER[y % 4][x % 4] + .5) / 16))
def write(name, says, text):
    open(LIB + name, 'w').write(f'; {says} Drawn by Tools/programs/art.py.\n' + text)
def ball(size, light=(-.45, -.55)):
    r = size / 2
    def dot(x, y):
        a, b = (x + .5 - r) / r, (y + .5 - r) / r
        d = a * a + b * b
        if d > 1: return 0
        if d > .76: return 3
        v = a * light[0] + b * light[1] + math.sqrt(1 - d) * .7
        return 1 + shade(1 - max(0, min(1, v * 1.15)), 3, x, y) if v < .82 else 1
    return dot

# The letters there are already
font = {}
source = open(LIB + 'font.inc').read().split('\n')[2:]
for i in range(59):
    font[chr(32 + i)] = [re.search('"(.*)"', l).group(1) for l in source[i * 9 + 1:i * 9 + 9]]
def big(letter):
    """Twice the size, rounded off, with an edge and a light on it."""
    def on(x, y):
        return 0 <= x < 8 and 0 <= y < 8 and font[letter][y][x] == '3'
    def ink(x, y):
        # (Corners of the big squares go round, if there's something beside them.)
        a, b, i, j = x // 2, y // 2, x % 2 * 2 - 1, y % 2 * 2 - 1
        return on(a, b) and (on(a + i, b) or on(a, b + j)) or not on(a, b) and on(a + i, b) and on(a, b + j) and on(a + i, b + j)
    def dot(x, y):
        x, y = x - 2, y - 1
        if ink(x, y):
            return 1 if y % 16 < 6 or not ink(x, y - 1) else 2
        return 3 if any(ink(x + i, y + j) for i in (-1, 0, 1) for j in (-1, 0, 1)) else 0
    return dot

# MARK: Hello

def weave(x, y):
    """Ribbons over and under one another: 32 by 32, which goes on for ever."""
    a, b = (x + y) % 32, (x - y) % 32
    over = ((x + y) // 32 + (x - y) // 32) % 2 == 0
    def ribbon(t):
        return None if not 3 <= t < 13 else 2 if t in (3, 12) else 1 if 5 <= t < 8 else 0
    p, q = ribbon(a % 16), ribbon(b % 16)
    first = ((a // 16) + (b // 16)) % 2 == 0
    v = (p if p is not None else q) if first else (q if q is not None else p)
    return 0 if v is None else [1, 0, 2][v]
write('hello.inc', 'Pictures for Hello: a pattern of ribbons, four by four tiles; letters; and a ball.',
    part('Weave', rows(32, 32, weave)) + part('Letters', ''.join(tall(16, 16, big(c)) for c in 'HELO'), 'two tall sprites each') + part('Ball', tall(16, 16, ball(16))))

# MARK: Kite

def noise(seed, i):
    v = math.sin(i * 127.1 + seed * 311.7) * 43758.5453
    return v - math.floor(v)
def profile(seed, waves):
    """How high hills are, all the way round 256."""
    return [sum(a * math.sin(2 * math.pi * (k * x / 256 + noise(seed, k))) for k, a in waves) for x in range(256)]
far = [75 + v for v in profile(1, [(2, 7), (3, 5), (7, 2.5), (13, 1)])]
near = [106 + v for v in profile(2, [(1, 4), (3, 4), (5, 2)])]
CLOUDS = [(30, 20, 26), (52, 24, 18), (118, 38, 22), (134, 34, 16), (186, 14, 24), (208, 18, 28), (76, 48, 12)]
TREES = [(int(noise(5, i) * 16) * 16 + 4, noise(6, i)) for i in range(9)]
def scene(x, y):
    if y < 56:
        best = 0
        for cx, cy, r in CLOUDS:
            dx = (x - cx + 128) % 256 - 128
            for ox, oy, s in ((0, 0, .5), (-.55, .16, .32), (.55, .14, .34), (.2, -.2, .36)):
                a, b = (dx - ox * r) / (s * r), (y - cy - oy * r) / (s * r * .8)
                if a * a + b * b < 1 and y < cy + r * .3:
                    best = max(best, 2 if b + a * .3 > .35 + (BAYER[y % 4][x % 4] / 16 - .5) * .5 else 1)
        return [0, 1, 2][best]
    if y < 96:
        d = y - far[x]
        if d < 0: return 0
        # Snow, then rock lit from the left
        slope = far[(x + 2) % 256] - far[(x - 2) % 256]
        return 1 + shade(.25 + d / 45 + slope / 14, 3, x, y)
    if y < 120:
        d = y - near[x]
        for tx, t in TREES:
            w = (x - tx + 128) % 256 - 128
            top = near[tx % 256] - 9 - t * 5
            if abs(w) < (y - top) * .38 and top < y < near[tx % 256] + 3 and abs(w) < 5:
                return 3 if w > -1 or y % 4 == 3 else 2
        if d < 0: return 0
        return 1 + shade(d / 22 + .05 * math.sin(x / 9), 3, x, y)
    d, x = (y - 120) / 24, x % 32       # (this much of it over and over, so as not to run out of tiles)
    n = noise(9, (x // 2) + (y // 2) * 131)
    if n > .975 and d > .15: return 3
    if abs(math.sin(x * 2 * math.pi / 32 + y * .9)) > .93 - d * .12: return 2
    return shade(d * .9, 3, x, y) if (x + y) % 2 else 1
tiles, order = {}, []
def number(cx, cy):
    t = tuple(tuple(scene(cx * 8 + x, cy * 8 + y) for x in range(8)) for y in range(8))
    if t not in tiles:
        tiles[t] = len(order)
        order.append(t)
    return tiles[t]
land = [[number(x, y) for x in range(32)] for y in range(18)]
print('Kite:', len(order), 'tiles')
assert len(order) <= 256

def kite(x, y):
    x, y = x - 15.5, y - 12
    top, side = 11.5, 12.5
    long = top if y < 0 else 18.5
    d = abs(x) / side + abs(y) / long
    if d > 1: return 0
    if d > .87 or abs(x) < .8 or abs(y) < .6: return 3
    return 1 if (x < 0) == (y < 0) else 2
def bow(x, y):
    a, b = abs(x - 3.5), abs(y - 3.5)
    if y > 7: return 0
    return (3 if a < 1 else 1 if x < 4 else 2) if b < a * .8 + .6 and a < 4 else 0
def knot(x, y):
    return 1 if y == 3 and x in (3, 4) else 0
def child(x, y):
    """Someone small, from behind, with an arm up."""
    h = (x - 6.5) ** 2 + (y - 4) ** 2
    if h < 11: return 3 if y < 5 else 1
    if 8 <= y < 17 and abs(x - 6.5) < 3 + (y - 8) * .12: return 2 if x < 9 else 3
    if abs((x - 9) - (8 - y) * .9) < 1.2 and 1 <= y < 10 and x > 8: return 1
    if 17 <= y < 23 and (abs(x - 5) < 1.2 or abs(x - 8) < 1.2): return 3
    return 0
def mix(a, b, t):
    return tuple(int(p + (q - p) * t + .5) for p, q in zip(a, b))
def hexes(*c):
    return ', '.join('$' + (v if isinstance(v, str) else '%02X%02X%02X' % v) for v in c)
def of(h):
    return tuple(int(h[i:i + 2], 16) for i in (0, 2, 4))
def sky(*stops):
    """A colour for each line, going from one of these to the next: the low bytes, then the high."""
    c = []
    for y in range(144):
        t = min(y / 95, 1) * (len(stops) - 1)
        i = min(int(t), len(stops) - 2)
        r, g, b = mix(of(stops[i]), of(stops[i + 1]), t - i)
        c.append((r * 31 + 127) // 255 | (g * 31 + 127) // 255 << 5 | (b * 31 + 127) // 255 << 10)
    c += [c[0]] * 112
    line = lambda v: ''.join('        db      ' + ', '.join(f'${x:02X}' for x in v[i:i + 16]) + '\n' for i in range(0, 256, 16))
    return line([v & 255 for v in c]) + line([v >> 8 for v in c])
TIMES = [
    ('Day', ('2F7FD8', '6CB4F0', 'C8ECFC'), [('000000', 'FFFFFF', 'C4DCF0', '000000'), ('000000', 'B4C4E4', '7C90C4', '5468A0'), ('5468A0', 'A8D860', '5CA840', '2C6C38'), ('B0DC58', '78BC40', '48943C', 'FFE048')]),
    ('Dusk', ('2C1C60', '9C3C80', 'F87850', 'FFD888'), [('000000', 'FFC0A8', 'D07898', '000000'), ('000000', 'C06890', '803C7C', '4C2460'), ('4C2460', '94703C', '5C4040', '301C38'), ('B08C3C', '7C5C38', '4C3838', 'FFB860')]),
    ('Night', ('040414', '0C1440', '284878'), [('000000', '586898', '303C68', '000000'), ('000000', '3C5080', '24305C', '141C40'), ('141C40', '28584C', '183840', '0C1C2C'), ('24584C', '18403C', '0C2830', 'A8B8E0')]),
]
BLANK = ('000000',) * 4
write('kite.inc', 'Pictures and colours for Kite: the land and the sky, by day, at dusk and by night; and the kite.',
    f'DEF LAND_TILES EQU {len(order)}\n        SECTION "Land", ROMX, ALIGN[4]\n' + part('Land', ''.join(rows(8, 8, lambda x, y, t=t: t[y][x]) for t in order)) + part('LandMap', ''.join('        db      ' + ', '.join(map(str, r)) + '\n' for r in land), 'which tile goes where')
    + '        SECTION "Kite’s pictures", ROMX\n' + part('KitePictures', tall(32, 32, kite) + tall(8, 16, bow) + tall(8, 16, knot) + tall(16, 32, child), 'a kite of eight tall sprites, a bow for its tail, a bit of string, and who has hold of it')
    + ''.join(f'        SECTION "{n}", ROM0, ALIGN[8]\n' + part(n, sky(*s)) + f'{n}Colours:\n' + ''.join('        rgb     ' + hexes(*p) + '\n' for p in c + [BLANK] * 4) for n, s, c in TIMES)
    + 'KiteColours::\n' + ''.join('        rgb     ' + hexes(*p) + '\n' for p in [('000000', 'E83048', 'F8A028', '481028'), ('000000', '30A8C8', 'F8E050', '481028'), ('000000', 'F8C8A0', '3068C8', '402030')] + [BLANK] * 5))

# MARK: Pollen

SKY, LEAF, EARTH, PINK, WOOD, BLUE = range(6)
FLOWERS = [(10, 9, PINK), (14, 7, BLUE), (18, 10, PINK), (22, 8, BLUE), (26, 10, PINK), (29, 6, BLUE)]
hedge = [101 + v for v in profile(3, [(3, 2.5), (5, 2), (11, 1.5)])]
def inside(x, y, *circles):
    return max((1 - math.hypot(x - a, y - b) / r for a, b, r in circles), default=0)
def garden(x, y):
    """Which palette, and which of its colours."""
    if y >= 116:                                                # earth
        n = noise(4, x % 32 // 2 + y // 2 * 57)
        return EARTH, 3 if y == 116 or n > .94 else 2 if n > .5 and (x + y) % 2 else 1 if n < .1 else 2 if y > 121 else 1 + (x + y) % 2
    for cx, cy, _ in FLOWERS:                                   # stalks, and a leaf each
        dx, top = x - cx * 8 - 8, cy * 8 + 15
        if y > top and abs(dx + .5 + math.sin((y - top) / 9)) < 1.3: return LEAF, 3 if dx + math.sin((y - top) / 9) > 0 else 2
        a, b = dx - 5, y - top - 13 + dx * .5
        if (a / 5) ** 2 + (b / 2.6) ** 2 < 1: return LEAF, 1 if b < 0 else 2
    if y > hedge[x]:                                            # grass
        blade = noise(8, x % 64) * 4
        return LEAF, 1 if y < hedge[x] + blade else 1 + shade((y - hedge[x]) / 15, 3, x, y)
    # A hive, hanging from the branch
    a, b = x - 46, y - 40
    wide = 10.5 - abs(b) ** 2 / 19
    if abs(b) < 12 and abs(a) < wide:
        if a * a + (b - 4) ** 2 < 8: return WOOD, 3
        if abs(a) > wide - 1.4: return WOOD, 3
        return WOOD, 2 if int(b + 12) % 5 == 4 or a > wide * .5 else 1
    if 27 <= y < 31 and 14 < x < 54: return WOOD, 3 if y == 30 or y == 27 else 2
    if 28 < y and abs(x - 11) < 6 + max(0, y - 100) * .5:        # its trunk
        n = math.sin(x * 1.7 + math.sin(y / 7) * 1.5)
        return WOOD, 3 if abs(x - 11) > 4.6 + max(0, y - 100) * .5 or n > .85 else 2 if n > .1 or x > 12 else 1
    leaves = inside(x, y, (8, 12, 22), (30, 9, 16), (0, 26, 14), (22, 22, 11))
    if leaves > 0:
        v = leaves * .9 + math.sin(x * .9) * math.sin(y * 1.1) * .22
        return LEAF, 3 if leaves < .06 else 1 + shade(1 - v * 1.1 - (22 - y) / 60, 3, x, y)
    c = inside(x, y, (104, 22, 11), (116, 18, 13), (130, 23, 10), (196, 34, 9), (207, 30, 12), (219, 35, 8))
    if c > 0 and y < (26 if x < 160 else 38): return SKY, 2 if y > (23 if x < 160 else 35) else 1
    return SKY, 0
def flower(wide):
    def dot(x, y):
        a, b = x - 7.5, y - 7.5
        r, t = math.hypot(a, b), math.atan2(b, a)
        if wide:
            if r < 2.6: return 3 if r > 1.7 else 1
            edge = 5.4 + 2.2 * math.cos(t * 6)
            return 0 if r > edge else 3 if r > edge - 1 else 2 if r > 4 else 1
        b -= 3
        edge = 3.4 - max(0, -b) * .35
        return 0 if abs(b) > 5 or abs(a) > edge else 3 if abs(a) > edge - 1 or abs(b) > 4.2 else 2
    return dot
seen, garden_tiles, where, paint = {}, [], [], []
def slot(t):
    if t not in seen:
        seen[t] = len(garden_tiles)
        garden_tiles.append(t)
    return seen[t]
for cy in range(16):
    for cx in range(32):
        dots = [[garden(cx * 8 + x, cy * 8 + y) for x in range(8)] for y in range(8)]
        count = {}
        for r in dots:
            for pal, v in r:
                if v: count[pal] = count.get(pal, 0) + 1
        paint.append(max(count, key=count.get) if count else SKY)
        where.append(slot(tuple(tuple(v for _, v in r) for r in dots)))
def cut(dot):
    return [slot(tuple(tuple(dot(cx * 8 + x, cy * 8 + y) for x in range(8)) for y in range(8))) for cy in range(2) for cx in range(2)]
OPEN, SHUT = cut(flower(True)), cut(flower(False))
def heart(full):
    def dot(x, y):
        a, b = (x - 3) / 3.4, (3.6 - y) / 3.4
        h = (a * a + b * b - .75) ** 3 - a * a * b ** 3
        return 0 if h > .02 or x > 6 else (1 if x < 3 and y < 3 else 3) if full else 1
    return dot
def jar(n):
    """A length of the honey: none, half or all of it."""
    return lambda x, y: 0 if y in (0, 7) else 3 if y in (1, 6) else 2 if x < n * 4 else 1 if (x + y) % 2 else 0
def small(dot):
    return slot(tuple(tuple(dot(x, y) for x in range(8)) for y in range(8)))
BAR = [small(heart(True)), small(heart(False)), small(jar(0)), small(jar(1)), small(jar(2))]
def tile(n):
    """Where there's room for it: the letters are from 32 to 90."""
    return n if n < 32 else n + 59
print('Pollen:', len(garden_tiles), 'tiles')
assert len(garden_tiles) <= 197
def bytes_of(v, wide=32):
    return ''.join('        db      ' + ', '.join(map(str, v[i:i + wide])) + '\n' for i in range(0, len(v), wide))

def insect(up, stripe, sting):
    def dot(x, y):
        # Wings first, as they're in front
        for wx, wy in ((6.5, 3.5), (9.5, 2.8)) if up else ((5.5, 11.5), (8, 12.2)):
            a, b = x - wx, y - wy
            e = (a / 2.5) ** 2 + (b / 3.4) ** 2
            if e < 1: return 3 if e > .62 else 1
        a, b = x - 7.5, y - 8.2
        e = (a / 6.4) ** 2 + (b / (3.4 if sting else 4.3)) ** 2
        if e < 1:
            if a > 3.2: return 1 if (x, y) == (12, 7) else 3
            return 3 if e > .74 or int(x + 1) % stripe == 0 else 2
        if sting and abs(b) < .8 and x < 2: return 3
        if x in (13, 14) and y in (3, 4) and (x - 13) == (4 - y): return 3
        return 0
    return dot
def sun(x, y):
    a, b = x - 7.5, y - 7.5
    r, t = math.hypot(a, b), math.atan2(b, a)
    if r < 4.6: return 3 if r > 3.8 else 1 if a + b < -1 else 2
    return 2 if 5.2 < r < 7.8 and math.cos(t * 8) > .55 else 0
def load(x, y):
    r = math.hypot(x - 3.5, y - 3.5)
    return 0 if r > 3.2 else 3 if r > 2.3 else 1 if x < 4 and y < 4 else 2
def puff(x, y):
    return 1 if (x, y) in ((1, 2), (5, 0), (6, 5), (2, 6), (3, 3)) else 2 if (x, y) in ((2, 2), (6, 1), (5, 5), (3, 6)) else 0
SKIES = [('8CD0F8', 'FFFFFF', 'C8E4F4'), ('F8C880', 'FFF0D0', 'F0A878'), ('7858A8', 'E898A8', 'A068A0')]
def colours(sky):
    a, cloud, under = sky
    dim = {0: 0, 1: .12, 2: .4}[SKIES.index(sky)]
    f = lambda *c: hexes(a, *(mix(of(v), of('302060'), dim) for v in c))
    return [hexes(a, cloud, under, '506080'), f('A8E048', '58A838', '1C5828'), f('D89858', 'A86838', '603820'), f('FFE0F0', 'F868A8', '981858'), f('F8C860', 'B87830', '583010'), f('E8F0FF', '6888F8', '283090'), hexes('FFF4D0', 'F8B8B0', 'F06060', 'D02840'), hexes('FFF4D0', 'F0B8A0', 'F8A820', '582818')]
lit = lambda name, v: ''.join('        rgb     ' + c + '\n' for c in v)
write('pollen.inc', 'Pictures and colours for Pollen: a garden, and those who live in it.',
    f'DEF GARDEN_TILES EQU {len(garden_tiles)}\nDEF HEART EQU {tile(BAR[0])}\nDEF NO_HEART EQU {tile(BAR[1])}\nDEF HONEY EQU {tile(BAR[2])}\n'
    + '        SECTION "Garden", ROMX\n' + part('Garden', ''.join(rows(8, 8, lambda x, y, t=t: t[y][x]) for t in garden_tiles))
    + part('GardenMap', bytes_of([tile(n) for n in where])) + part('GardenPaint', bytes_of(paint), 'and the colours for each')
    + part('Open', bytes_of([tile(n) for n in OPEN])) + part('Shut', bytes_of([tile(n) for n in SHUT]))
    + part('Flowers', ''.join(f'        dw      _SCRN0 + {y} * 32 + {x}\n        db      {x * 8 + 8}, {y * 8 + 8}\n' for x, y, _ in FLOWERS), 'where on the map, and the middle of each')
    + part('FlowerPaint', bytes_of([p for _, _, p in FLOWERS]))
    + part('Creatures', ''.join(tall(16, 16, d) for d in (insect(True, 4, False), insect(False, 4, False), insect(True, 3, True), insect(False, 3, True), sun)) + tall(8, 16, load) + tall(8, 16, puff) + ''.join(tall(16, 16, big(c)) for c in 'POLEN'), 'a bee, a wasp, the sun, pollen, a puff of it, and letters')
    + part('GardenColours', ''.join(lit('', colours(s)) for s in SKIES), 'by day, late, and at dusk')
    + part('CreatureColours', lit('', [hexes('000000', 'FFFFFF', 'F8C820', '402010'), hexes('000000', 'FFFFFF', 'F05820', '301020'), hexes('000000', 'FFF8A0', 'F8D030', 'F09018'), hexes('000000', 'FFF0A0', 'F8A820', '803008')] + [hexes(*BLANK)] * 4)))
