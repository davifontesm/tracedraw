import ast
from pathlib import Path

field = Path(os.environ["TRACE_NAME_FIELD"])
save_dir = Path(os.environ["TRACE_NAME_OUTPUT"])
for _ in range(80):
    if field.exists():
        break
    time.sleep(0.2)
x, y = (round(p) for p in ast.literal_eval(field.read_text()))
click(x, y)
combo("Control_L", "a")

# Send the same physical keys in the Hebrew layout on both revisions.
from Xlib import XK
keys = [d.keysym_to_keycode(XK.string_to_keysym(char)) for char in "tbh rumv"]
subprocess.run(["setxkbmap", "-layout", "il"], check=True)
time.sleep(0.4)
for kc in keys:
    xtest.fake_input(d, X.KeyPress, kc)
    d.sync()
    time.sleep(0.06)
    xtest.fake_input(d, X.KeyRelease, kc)
    d.sync()
    time.sleep(0.1)
shot("01-active-name-field")
subprocess.run(["setxkbmap", "-layout", "us"], check=True)
key("Return")
expected = save_dir / "אני רוצה.tdraw"
for _ in range(80):
    if expected.is_file() and expected.stat().st_size > 0:
        break
    time.sleep(0.2)
assert expected.stat().st_size > 0, list(save_dir.iterdir())
print("Written:", expected.name)
assert alive()
field.with_name("passed").touch()
