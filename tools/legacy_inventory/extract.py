"""Collect observations, never execute scripts or interpret a token as runtime proof."""

import re
import struct
import xml.parsers.expat as expat
from collections import defaultdict

from data_inventory import (
    ASSIGN, CDECL, DIRECTIVE, INCLUDE, TT_ENTRY, cfg_group, collapse, kind_of, shape, strip_comment,
)

FORMATS = "h dat map ini set aip frm bzn cfg dsl dsr lua odf spr tt xml".split()
DEPENDENCIES = "drl list mdf prf sol".split()
ARCHIVES = {"sta", "fpq", "zfs"}
ASSET = re.compile(
    r"""(?<![\w.])([\w.+/\\@%-]+\.(?:odf|list|sod|tga|dds|bmp|png|wav|mp3|ogg|bik|avi|spr|tt|xml|"""
    r"""h|aip|frm|lua|cfg|ini|bzn|mdf|map|dsl|drl|dsr|dat|set|sol|txt|dll))(?![\w.])""", re.I,
)
IDENT = re.compile(r"[a-z_]\w*", re.I)
DECL = re.compile(
    r"^(?:(?:static|const|unsigned|signed)\s+)*(\w+)\s+([a-z_]\w*)\s*((?:\[[^\]]*\]\s*)*)"
    r"(?:=\s*(.*)|;)$", re.I,
)


def parts(path):
    path = path.lower().replace("\\", "/")
    file = path.rsplit("/", 1)[-1]
    return path, file, file.rpartition(".")[2]


def schema(path):
    """Cache discriminator. Directory-specific readers need distinct keys."""
    path, file, ext = parts(path)
    if path == "events.odf":
        return path
    if ext == "cfg":
        # Only this exact file owns the canonical GUI support records.
        return file if file == "gui_interface.cfg" else cfg_group(path)
    if ext in {"ini", "map", "dat", "h", "set", "prf"}:
        return file
    if ext in ("dsl", "drl", "dsr"):
        family = "ai" if "/ai/" in "/" + path or file.endswith(("_script.dsl", "_rules.drl")) else "unclassified"
        if "/missions/" in "/" + path or "/missions_" in "/" + path:
            family = "mission"
        return f"{family}.{ext}"
    if ext == "xml":
        return "techtree.xml" if path.startswith("techtree/") else "xml"
    return ext


def family(kind, name):
    """The values are observed subscripts, never presumed valid engine limits."""
    if kind in ("key", "variable", "declaration", "module", "field"):
        return "".join(part if i % 2 else collapse(part) for i, part in
                       enumerate(re.split(r"(species8472|a2fo|sta64_)", name, flags=re.I)))
    return name


def subscripts(spelling, canonical):
    if spelling == canonical:
        return ()
    # Preserve the original zero padding. Numbers in literal prefixes such
    # as "A2FO" must not appear in the observed subscript ranges.
    parts = re.split(r"species8472|a2fo|sta64_", spelling, flags=re.I)
    return tuple(digit for part in parts for digit in re.findall(r"\d+", part))


def decode(data):
    if not data:
        return "empty", ""
    if data.startswith((b"\xff\xfe", b"\xfe\xff")):
        try:
            return "utf-16le" if data[0] == 255 else "utf-16be", data.decode("utf-16")
        except UnicodeError:
            return "malformed UTF-16", None
    if b"\0" in data or any(c < 8 or 13 < c < 26 for c in data[:2048]):
        return "binary", None
    try:
        return ("utf-8-sig" if data.startswith(b"\xef\xbb\xbf") else
                "ascii" if data.isascii() else "utf-8"), data.decode("utf-8-sig")
    except UnicodeError:
        return "windows-1252 candidate", data.decode("cp1252", "replace")


class Observations:
    def __init__(self, path, native):
        self.path, self.file, self.ext = parts(path)
        self.schema = schema(path)
        self.native = native
        self.seen = {(line, key.lower()): key for line, key in native.pop("assignments", [])}
        self.features = defaultdict(list)
        self.refs = defaultdict(list)
        self.notes = defaultdict(list)

    def add(self, kind, name, n, syntax="", parsed=None):
        if not name:
            return
        if len(name) > 512:
            self.note(f"oversize {kind} identifier", n)
            return
        self.features[kind, name, syntax, parsed].append(n)

    def ref(self, kind, name, n):
        name = name.strip(' \t"<>')
        if name and len(name) <= 1024:
            self.refs[kind, name].append(n)

    def assets(self, value, n):
        for target in ASSET.findall(value):
            self.ref("asset", target, n)

    def note(self, msg, n=0):
        self.notes[msg].append(n)

    def unknown(self, s, n):
        # Never capture free text labels, paths in user settings or executable symbols here.
        self.note("unclassified syntax " + shape(s[:256]), n)

    def result(self, encoding):
        for (n, _), key in self.seen.items():
            self.add("reader-only key", key, n, parsed=True)
            self.note("reader recognised an unclassified assignment", n)
        return {
            "schema": self.schema, "encoding": encoding, "reader": self.native,
            "features": [[*key, lines] for key, lines in self.features.items()],
            "refs": [[*key, lines] for key, lines in self.refs.items()],
            "notes": list(self.notes.items()),
        }


def binary(obs, data):
    if data.startswith(b"MZ") and len(data) >= 64:
        offset = struct.unpack_from("<I", data, 60)[0]
        if data[offset:offset + 4] == b"PE\0\0" and offset + 24 <= len(data):
            machine, count, header, flags = struct.unpack_from("<HH12xHH", data, offset + 4)
            if offset + 24 + header + count * 40 > len(data):
                obs.note("truncated PE section table", offset)
                return "malformed PE"
            # COFF metadata only. No imports, symbols, instructions or executable loading.
            label = "DLL" if flags & 0x2000 else "image"
            obs.schema += f"/PE {label}"
            obs.add("container", f"PE {label} {machine:#06x}", offset)
            obs.add("flags", f"COFF {flags:#06x}", offset + 22)
            obs.note("compiled image requires separate behavioural evidence")
            return "compiled PE"
    if data.startswith(b"\x1bLua") and len(data) > 4:
        obs.add("version", f"Lua chunk {data[4] >> 4}.{data[4] & 15}", 4)
        obs.note("compiled chunk not decoded")
        return "compiled Lua"
    if data.startswith(b"Inno Setup"):
        obs.add("container", "Inno Setup", 0)
        return "installer data"
    obs.add("structure", "opaque", 0, f"{len(data)} bytes")
    obs.note("unknown layout, need a format specification or reader")
    return "binary"


def map_data(obs, record):
    obs.schema += "/binary" if record["binary"] else "/text"
    obs.add("version", str(record["version"]), 0, parsed=True)
    for key in ("defend_time", "latinum_goal", "background", "mission", "starts", "declared_starts", "paths", "teams", "a1_declared_objects",
                "transforms", "lights", "a1_state", "a2_references", "starfield", "tree", "scripts"):
        if record.get(key):
            obs.add("record", key, 0, parsed=True)
    for kind, (_, offset, lo, hi) in record.get("record_types", {}).items():
        obs.add("binary tag", kind, offset, f"{lo}..{hi} bytes", True)
    if record.get("background"):
        obs.ref("model", record["background"], 0)
    if record["mission"]:
        obs.add("mission type", str(record["mission"]), 0, parsed=True)
    for k, target in (("tree", "asset"), ("starfield", "odf")):
        obs.ref(target, record[k] or "", 0)
    for script in record["scripts"]:
        obs.ref("script", script, 0)
    for i, name in enumerate(record["objects"], 1):
        obs.add("record", "object", i, parsed=True)
        obs.ref("odf", name, i)
    obs.native["details"] = {k: v for k, v in record.items() if k not in
                             ("tree", "starfield", "scripts", "objects", "background")}


LUA_TOKEN = re.compile(
    r"""(?:--)?\[(?P<eq>=*)\[.*?(?:\](?P=eq)\]|\Z)|--[^\n]*|"""
    r""""(?:\\.|[^"\\])*"|'(?:\\.|[^'\\])*'|[a-zA-Z_]\w*(?:[.:][a-zA-Z_]\w*)*|"""
    r"""\S""", re.S,
)
LUA_RESERVED = set("and break do else elseif end false for function goto if in local nil not or "
                   "repeat return then true until while".split())


def lua_data(obs, text):
    # Record lexical leads, not the result of resolving Lua values or evaluating a call.
    prior, name, name_line, role = "", "", 0, ""
    line, pos = 1, 0
    for match in LUA_TOKEN.finditer(text):
        line += text.count("\n", pos, match.start())
        word = match[0]
        this_line = line
        pos = match.end()
        line += word.count("\n")
        if word.startswith("--"):
            continue
        string = word.startswith(("'", '"')) or match["eq"] is not None
        if string:
            value = word[1:-1] if match["eq"] is None else word[2 + len(match["eq"]):-2 - len(match["eq"])]
            if name == "class":
                obs.add("class", value, this_line)
            else:
                obs.assets(value, this_line)
            if name in ("require", "dofile", "loadfile") and prior in ("(", name):
                obs.ref("module" if name == "require" else "script", value, this_line)
        if name and prior == name and name not in LUA_RESERVED:
            if role == "function":
                obs.add("function", name, name_line)
            elif word in ("(", "{") or string:
                obs.add("call", name, name_line)
            elif word == "=":
                obs.add("assignment", name, name_line)
            elif name.isupper():
                obs.add("constant", name, name_line)
        if not string and IDENT.match(word):
            role, name, name_line = prior, word, this_line
        elif word != "(":
            name = ""
        prior = word if not string else "string"


def xml_data(obs, text):
    stack = []
    parser = expat.ParserCreate()

    def start(name, attrs):
        if len(stack) >= 128:
            raise ValueError("excessive XML nesting")
        if not stack:
            obs.schema += "/" + name
        stack.append(name)
        path = "/".join(stack)
        n = parser.CurrentLineNumber
        obs.add("element", path, n)
        for attr, val in attrs.items():
            obs.add("attribute", path + "@" + attr, n, kind_of(val))
            if attr.lower() == "odf":
                obs.ref("odf", val, n)
            elif "include" in name.lower() and attr.lower() in ("href", "file", "path", "src"):
                obs.ref("include", val, n)
            else:
                obs.assets(val, n)

    def forbidden(*_):
        raise ValueError("DTDs and entities are unsupported")

    parser.StartDoctypeDeclHandler = forbidden
    parser.ExternalEntityRefHandler = forbidden
    parser.StartElementHandler = start
    parser.EndElementHandler = lambda name: stack.pop()
    try:
        parser.Parse(text, True)
    except (expat.ExpatError, ValueError) as error:
        obs.note("strict XML " + str(error), parser.CurrentLineNumber)


def directive(obs, s, n):
    match = DIRECTIVE.match(s)
    if not match:
        return False
    name = match[1]
    obs.add("directive", "#" + name, n)
    rest = s[match.end():].strip()
    if name.lower() == "include":
        inc = INCLUDE.match(s)
        if inc:
            obs.ref("include", inc[1], n)
        else:
            obs.note("unresolved include expression", n)
    elif name.lower() == "define":
        key = IDENT.match(rest)
        if key:
            value = rest[key.end():].strip().rstrip(";").strip()
            parsed = obs.seen.pop((n, key[0].lower()), None) is not None if obs.ext == "h" else None
            obs.add("define", key[0], n, kind_of(value), parsed)
            if IDENT.fullmatch(value) and value.lower() not in ("false", "true"):
                obs.ref("alias", value, n)
            obs.assets(value, n)
        else:
            obs.note("malformed define", n)
    elif name.lower() in {"ifndef", "ifdef", "undef", "if", "elif"}:
        for key in IDENT.findall(rest):
            if key != "defined":
                obs.ref("symbol", key, n)
    return True


def assignment(obs, key, value, n, section, type_name="", dimensions=""):
    ext = obs.ext
    value = value.strip().rstrip(";").strip()
    token = value.strip('"')
    kind = "variable" if ext == "aip" else "declaration" if type_name else "key"
    parsed = None
    if ext in ("odf", "list", "h"):
        parsed = obs.seen.pop((n, key.lower()), None) is not None
    if ext == "ini" and section:
        key = section + "/" + key
    obs.add(kind, key, n, (type_name + dimensions + " " + kind_of(value)).strip(), parsed)
    for symbol in IDENT.findall(dimensions):
        obs.ref("symbol", symbol, n)
    if key.lower() == "classlabel" and ext == "odf":
        obs.add("class", token, n)
    if key.lower() in {"mod/parentmod", "mod/profile", "mod/assetversion", "mod/standalone",
                       "mod/ignoreparentmaps"}:
        if key.lower() == "mod/parentmod":
            obs.ref("parent", token, n)
        else:
            obs.add("setting", key + "=" + token, n)
    if key.lower().startswith("modules/"):
        obs.add("module name", token, n)
    if ext in ("odf", "list"):
        if re.fullmatch(r"(?:(?:weapon|builditem|standardunits|minimalunits|superunits)\d+|ordname|"
                        r"fireball|selfdestruct|shockwave|physicsfile|trekphysicsfile|createobject)", key, re.I):
            if token.lower() == "null":
                obs.add("sentinel", key + "=null", n)
            elif token:
                obs.ref("odf", token, n)
            return
        if IDENT.fullmatch(value) and value.lower() not in ("false", "true"):
            obs.ref("identifier", value, n)
    obs.assets(value, n)


def table_line(obs, s, n, section):
    fields = s.split()
    key = fields[0]
    if obs.ext == "tt":
        match = TT_ENTRY.match(s)
        if not match:
            obs.unknown(s, n)
            return
        count, targets = match[3], match[4].split()
        obs.add("count", count, n, "prerequisites")
        obs.ref("odf", match[1] + (match[2] or ""), n)
        for target in targets:
            obs.ref("odf", target, n)
        if count.lstrip("-").isdigit() and len(count) < 10 and int(count) >= 0 and int(count) != len(targets):
            obs.note("declared prerequisite count differs from tokens", n)
    elif obs.ext == "spr":
        for flag, value in re.findall(r"(@\w+)(?:\s*=\s*([^\s]+))?", s):
            obs.add("directive" if s.startswith(flag) else "flag", flag, n,
                    kind_of(value) if value else str(len(fields) - 1) + " operands")
            if value and flag.lower() in ("@tmaterial", "@auto"):
                obs.add("enum", flag + "=" + value, n)
            elif flag.lower() == "@anim":
                obs.ref("animation", value, n)
        if key.startswith("@"):
            if key.lower() == "@include" and len(fields) > 1:
                obs.ref("include", fields[1], n)
            elif key.lower() == "@sprite_node" and len(fields) > 2:
                obs.ref("defines sprite node", fields[1], n)
                obs.ref("sprite", fields[2], n)
                if len(fields) > 3 and fields[3].lower() != "const":
                    obs.ref("animation", fields[3], n)
            elif key.lower() in ("@animation", "@define", "@emitter") and len(fields) > 1:
                role = {"@animation": "animation", "@define": "sprite", "@emitter": "emitter"}[key.lower()]
                obs.ref("defines " + role, fields[1], n)
                for val in fields[2:]:
                    obs.ref("sprite", val, n)
            else:
                obs.assets(s, n)
        elif (emitter := re.fullmatch(r"(\w+)\s*=\s*(.*)", s)):
            obs.add("emitter field", emitter[1], n, kind_of(emitter[2]))
            if emitter[1].lower() == "sprite":
                obs.ref("sprite", emitter[2], n)
            elif emitter[1].lower() == "type":
                obs.add("emitter type", emitter[2], n)
        elif key.lower().endswith("_table"):
            obs.add("table", key, n)
        elif key.lower() in ("color", "colour", "draw", "offset", "u_offset", "v_offset", "width"):
            obs.add("track", key, n, kind_of(s[len(key):]))
            if len(fields) >= 4:
                obs.add("interpolation", fields[3], n)
        elif re.match(r"[+.\d-]", key):
            obs.add("record", "numeric row", n, kind_of(s))
        elif len(fields) >= 2:
            obs.add("record", "sprite", n, str(len(fields) - 1) + " operands")
            obs.ref("defines sprite", key, n)
            obs.ref("texture", fields[1], n)
            obs.assets(" ".join(fields[2:]), n)
        else:
            obs.unknown(s, n)
    elif obs.ext == "set":
        if s.lower() in ("none", "-"):
            obs.add("sentinel", s, n)
        elif ".bzn" in s.lower():
            obs.add("record", "mission", n)
            obs.assets(s, n)
        else:
            obs.unknown(s, n)
    elif obs.ext == "map":
        if key.startswith(("+", "-")) or obs.file == "gamekey.map":
            obs.add("binding" if obs.file != "label.map" else "label", key, n, section)
            if obs.file != "label.map":
                for ident in IDENT.findall(s[len(key):]):
                    obs.ref("input", ident, n)
        else:
            obs.unknown(s, n)
    elif obs.ext == "dat" or obs.schema == "events.odf":
        obs.add("field", key, n, kind_of(s[len(key):]))
        obs.assets(s, n)
    else:
        obs.unknown(s, n)


def lines(obs, text):
    ext, section, array = "dat" if obs.schema == "events.odf" else obs.ext, "", ""
    if "/*" in text and ext not in ("odf", "list"):
        # Decorative //***** separators must not eat the assignments between them.
        comments = re.compile(r'"[^"\n]*"|//[^\n]*|/\*.*?\*/', re.S)
        text = comments.sub(lambda m: (" " + "\n" * m[0].count("\n")) if m[0].startswith("/*") else m[0], text)
    for n, raw in enumerate(text.splitlines(), 1):
        s = strip_comment(raw) if "//" in raw else raw.strip()
        if not s or s.startswith((";", "!;")):
            continue
        if ext == "tt" and "#" in s:
            # A leading include may have a quoted path containing a hash.
            # Hash comments also start immediately after a prerequisite.
            if s.startswith("#"):
                include = re.match(r'^#\s*include\s*(?:"([^"]+)"|<([^>]+)>|([^#\s]+))', s)
                if include and re.match(r'^#\s*include(?=[\s"<])', s):
                    obs.add("directive", "#include", n)
                    obs.ref("include", next(x for x in include.groups() if x), n)
                elif re.match(r'^#\s*include\b', s):
                    obs.note("unresolved include expression", n)
                continue
            s = s.partition("#")[0].rstrip()
        if s.startswith("#"):
            if not directive(obs, s, n) and ext not in ("map", "dat", "spr", "tt", "ini"):
                obs.unknown(s, n)
            continue
        if ext == "ini":
            if s.startswith("[") and "]" in s:
                section = s[1:s.index("]")].strip()
                obs.add("section", section, n)
            elif "=" in s:
                key, value = s.split("=", 1)
                assignment(obs, key.strip(), value, n, section)
            else:
                obs.unknown(s, n)
            continue
        if s.startswith("}"):
            section, array = "", ""
            continue
        if s in ("{", "};"):
            continue
        if ext == "dat" and "{" in s:
            section, s = (part.strip() for part in s.split("{", 1))
            obs.add("event", section, n)
            s = s.rstrip("}").strip()
            if not s:
                continue
        if ext == "map" and re.fullmatch(r"[^{}+]+\s*\{", s):
            section = s[:-1].strip()
            obs.add("section", section, n)
            continue
        if ext in ("tt", "spr", "map", "set", "dat"):
            if ext == "map" and s.startswith(("+", "-")):
                s = s[0] + s[1:].lstrip()
            table_line(obs, s, n, section)
            continue
        if array and ext in ("aip", "frm"):
            if ext == "frm" and re.match(r"[{+-]?\s*\d", s):
                obs.add("record", "formation slot", n, str(len(s.rstrip(",").split(","))) + " fields")
                for code in re.findall(r"'([^']+)'", s):
                    obs.add("formation flag", code, n)
            elif ext == "aip" and '"' in s:
                obs.add("record", "build list entry", n, str(len(s.rstrip(",").split(","))) + " fields")
                for target in re.findall(r'"([^"]+)"', s):
                    obs.ref("odf", target, n)
            else:
                obs.unknown(s, n)
            if "};" in s:
                array = ""
            continue
        match = ASSIGN.match(s)
        if match:
            assignment(obs, match[1], match[2], n, section)
            continue
        if ext in ("h", "aip", "cfg", "frm"):
            decl = CDECL.match(s)
            if decl:
                type_name, key, dimensions, value = decl.groups()[1:]
            else:
                decl = DECL.match(s)
                if decl:
                    type_name, key, dimensions, value = decl.groups()
            if decl:
                assignment(obs, key, value or "", n, section, type_name, (dimensions or "").strip())
                if dimensions and (value or "").strip() in ("", "{"):
                    array = key
                continue
        if s.startswith('"') and ext in ("list", "odf", "cfg", "h"):
            if re.match(r'^"[^"]*"\s+[^"\s]', s) and "=" not in s:
                obs.add("record", "table row", n)
            else:
                obs.add("record", "string continuation", n)
            obs.assets(s, n)
        elif s.startswith("[") and s.endswith("]"):
            obs.add("section", s[1:-1], n)
        else:
            obs.unknown(s, n)


def string_table(obs, text):
    # Only keep symbolic identifiers. The paired human-readable strings can
    # span lines and are never report data. Native counts include prose keys.
    token = re.compile(r'//[^\n]*|/\*.*?\*/|"(?:\\.|[^"\\])*"', re.S)
    pos, n, key = 0, 1, True
    for literal in token.finditer(text):
        n += text.count("\n", pos, literal.start())
        if literal[0].startswith('"'):
            if key:
                obs.add("record", "localised string", n)
                value = literal[0][1:-1]
                if re.fullmatch(r"[\w.-]+", value):
                    obs.ref("defines string", value, n)
            key = not key
        n += literal[0].count("\n")
        pos = literal.end()
    if not key:
        obs.note("unpaired string literal", n)


def text_map(obs, text):
    """BZN scalar names and array sizes use a header line, then a value line."""
    pending = False
    for n, raw in enumerate(text.splitlines(), 1):
        s = raw.strip()
        field = re.fullmatch(r"([a-zA-Z_]\w*)\s*(\[\d+\])?\s*=\s*(.*)", s)
        if field:
            obs.add("map field", field[1], n, field[2] or "")
            pending = not field[3]
        elif s.startswith("[") and s.endswith("]"):
            obs.add("block", s[1:-1], n)
            pending = False
        elif pending:
            pending = False
        elif s and s not in ("{", "}"):
            obs.unknown(s, n)


def preferences(obs, text):
    """Recognise the text envelope. Keep field shapes, never private values."""
    field = re.compile(r"^([a-zA-Z_]\w*)\s*(?:\[(\d+)\])?\s*=\s*(.*)$")
    found = False
    for n, raw in enumerate(text.splitlines(), 1):
        line = raw.strip()
        match = field.fullmatch(line)
        if match:
            name, size, value = match.groups()
            if size:
                obs.add("array", name, n, f"[{size}]")
            elif re.fullmatch(r"(?:[a-fA-F0-9]{2})+", value):
                obs.add("encoded field", name, n, f"hex {len(value) // 2} bytes")
                found |= name.lower() == "setupdetails"
            else:
                obs.note("unclassified preference field", n)
        elif line and line not in ("{", "}") and not NUMERIC_ROW.fullmatch(line):
            obs.note("unclassified preference row", n)
    if found:
        obs.schema += "/hex"
        obs.note("setupDetails payload requires version-specific evidence")
    else:
        obs.note("setupDetails not recognised in preferences")


NUMERIC_ROW = re.compile(r"(?:[ \t,+.0-9Ee-]+)")


def extract(path, data, native):
    obs = Observations(path, native)
    info = native.pop("map", None)
    if native.get("error"):
        obs.note(native["error"])
    if native.get("warnings"):
        obs.note(f"{native['warnings']} reader warnings, inspect with the named reader")
    if info is not None:
        map_data(obs, info)
        if info["binary"]:
            return obs.result("binary")
    encoding, text = decode(data)
    if encoding.startswith("utf-16") and native.get("reader"):
        obs.note("reader encoding unconfirmed for UTF-16")
    if not data:
        obs.note("empty document")
    elif text is None or data.startswith((b"MZ", b"\x1bLua")):
        return obs.result(binary(obs, data))
    elif obs.ext == "map" and (
        obs.file in ("armada2.map", "fleetopshook.map", "fleetops.map", "folaunch.map")
        or re.search(r"Start\s+Length\s+Name\s+Class", text[:2048])
    ):
        obs.schema = "linker.map"
        obs.add("structure", "linker map", 0)
    elif obs.file == "settings.prf":
        preferences(obs, text)
    elif obs.ext in ("dsr", "drl", "dsl", "prf") or (
        obs.ext == "dat" and obs.file != "events.dat"
    ) or (obs.ext == "set" and obs.file not in ("mshell.set", "mshelldemo.set")):
        obs.add("structure", "unclassified text", 0)
        obs.note("no verified text schema for this document")
    elif obs.file == "dynamic_localized_strings.h":
        string_table(obs, text)
    elif obs.ext in ("bzn", "sol"):
        text_map(obs, text)
    elif obs.ext == "lua":
        lua_data(obs, text)
    elif obs.ext == "xml":
        xml_data(obs, text)
    else:
        lines(obs, text)
    return obs.result(encoding)
