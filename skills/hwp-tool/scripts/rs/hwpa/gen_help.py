import os, subprocess, sys
here = os.path.dirname(os.path.abspath(__file__))
tool = os.path.join(here, "..", "..", "hwp_tool.py")
out = os.path.join(here, "help")
cmds = ["read", "info", "replace", "fields", "fill", "export-json", "import-json", "write", "convert", "edit", "render",
        "compare", "check", "outline", "actions", "diff", "form-map", "form-fill", "typeset"]
env = dict(os.environ, PYTHONIOENCODING="utf-8")
rs = ["pub fn text(cmd: Option<&str>) -> Option<&'static [u8]> {", "    Some(match cmd {"]
for c in [None] + cmds:
    r = subprocess.run([sys.executable, tool] + ([c] if c else []) + ["--help"], capture_output=True, env=env)
    assert r.returncode == 0, (c, r.stderr)
    name = c or "_top"
    open(os.path.join(out, name + ".txt"), "wb").write(r.stdout)
    key = f'Some("{c}")' if c else "None"
    rs.append(f'        {key} => include_bytes!("../help/{name}.txt"),')
rs += ["        _ => return None,", "    })", "}", ""]
open(os.path.join(here, "src", "help.rs"), "w", encoding="utf-8", newline="\n").write("\n".join(rs))
