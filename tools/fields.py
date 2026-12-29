"""Makes src/fields.json, the names of everything in the game's telemetry, from the Star Citizen SDK:

  python tools/fields.py SDK/crates/sc-telemetry-proto/proto/sc/game/telemetry/v1 > src/fields.json

Of a message: its fields by number, each with a name and what it is. That is "float", "bool" and so on, the
name of another message, or of a list of named states. A "+" stands before what can come more than once, and
a "?" before what the game leaves out if it has nothing to say. Without it, a missing value is a zero.
"""
import json, re, sys
text = re.sub(r'//.*', '', ''.join(open(f'{sys.argv[1]}/{f}', encoding='utf-8').read() for f in ('types.proto', 'api.proto')))
messages, states = {}, {}
for m in re.finditer(r'\b(message|enum)\s+(\w+)\s*\{', text):
    depth, i = 1, m.end()
    while depth: depth += {'{': 1, '}': -1}.get(text[i], 0); i += 1
    body = text[m.end():i - 1]
    if m[1] == 'enum':
        names = {int(n): name for name, n in re.findall(r'(\w+)\s*=\s*(\d+);', body)}
        prefix = names[0].removesuffix('UNSPECIFIED')
        states[m[2]] = {n: name.removeprefix(prefix).replace('_', ' ').lower() for n, name in names.items() if n}
    else:
        messages[m[2]] = re.sub(r'enum\s+\w+\s*\{[^}]*\}', '', body)
MARK = {'repeated ': '+', 'optional ': '?', '': ''}
fields = {name: {int(n): [field, MARK[rule] + kind.split('.')[-1]] for rule, kind, field, n in re.findall(r'(repeated |optional |)([\w.]+)\s+(\w+)\s*=\s*(\d+);', body)} for name, body in messages.items()}
used, todo = {}, ['TelemetryStreamResponse']
while todo:
    name = todo.pop()
    if name in used: continue
    used[name] = fields.get(name) or states[name]
    if name in fields: todo += [kind.lstrip('+?') for _, kind in fields[name].values() if kind.lstrip('+?') in fields or kind.lstrip('+?') in states]
print(json.dumps({'messages': {n: v for n, v in sorted(used.items()) if n in fields}, 'states': {n: v for n, v in sorted(used.items()) if n in states}}, indent=1))
