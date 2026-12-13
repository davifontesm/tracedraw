import ast
import math
from pathlib import Path

from Xlib import XK

data = Path(os.environ["TRACE_WHEEL_DATA"])
patched = os.environ["TRACE_WHEEL_VERSION"] == "after"

for _ in range(70):
    if data.exists():
        break
    time.sleep(0.2)

def wheel():
    return ast.literal_eval(data.read_text())

def dot(hue, saturation):
    x, y, r, _, _ = wheel()
    angle = math.radians(hue)
    distance = r * (0.2 + 0.8 * saturation)
    return (round(x + math.cos(angle) * distance), round(y - math.sin(angle) * distance))

def check(hue, saturation, brightness, original):
    for before, after in zip(original, wheel()[3]):
        dh = (after[0] - before[0] + 180) % 360 - 180
        assert abs(dh - hue) < 2.5, (before, after, hue)
        assert abs(after[1] - before[1] - saturation) < 0.03, (before, after, saturation)
        assert abs(after[2] - before[2] - brightness) < 0.03, (before, after, brightness)

def with_modifier(name, start, end):
    kc = d.keysym_to_keycode(XK.string_to_keysym(name))
    xtest.fake_input(d, X.KeyPress, kc)
    d.sync()
    time.sleep(0.1)
    drag(*start, *end)
    xtest.fake_input(d, X.KeyRelease, kc)
    d.sync()
    time.sleep(0.2)

assert alive()
print("initial wheel", wheel())
h, s, _ = wheel()[3][0]
move(600, 600)
shot("01-roda")
before = wheel()[3]
drag(*dot(h, s), *dot(h + 30.0, s - 0.16))
shot("02-arraste")
if patched:
    check(30.0, -0.16, 0.0, before)
    h, s, _ = wheel()[3][0]
    before = wheel()[3]
    with_modifier("Control_L", dot(h, s), dot(h - 20.0, s + 0.2))
    check(0.0, 0.2, 0.0, before)
    shot("03-ctrl")
    h, s, _ = wheel()[3][0]
    before = wheel()[3]
    x, y = dot(h, s)
    with_modifier("Shift_L", (x, y), (x, y - round(0.14 * wheel()[2])))
    check(0.0, 0.0, 0.14, before)
    shot("04-shift")
    time.sleep(1.6)
    shot("05-dica")
    print("wheel before undo", wheel())
    combo("Control_L", "z")
    check(0.0, 0.0, 0.0, before)
    shot("06-desfazer")
print("final wheel", wheel())
assert alive()
data.with_name("passed").touch()
