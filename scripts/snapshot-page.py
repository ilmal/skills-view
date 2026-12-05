#!/usr/bin/env python3
# Usage: snapshot-page.py web/dist snapshot.json out.html
# snapshot.json comes from skills-view-snapshot (a scrub, showcase skills only).
# Assemble one self-contained page: the built Solid app with its CSS (fonts as
# data URIs), JS inline, and the scrubbed snapshot as <script id="snapshot">.
import base64, re, sys, pathlib
dist = pathlib.Path(sys.argv[1]); snap = pathlib.Path(sys.argv[2]).read_text(); out = pathlib.Path(sys.argv[3])
assets = dist / 'assets'
css = next(assets.glob('index-*.css')).read_text()
js = next(assets.glob('index-*.js')).read_text()
def font(m):
    name = m.group(1)
    if name.endswith('.woff'):
        return 'url(data:font/woff;base64,)'  # woff2 is enough; empty fallback is skipped by the browser
    data = base64.b64encode((assets / name).read_bytes()).decode()
    return f'url(data:font/woff2;base64,{data})'
css = re.sub(r'url\(\./([^)]+)\)', font, css)
css = re.sub(r',\s*url\(data:font/woff;base64,\)\s*format\("woff"\)', '', css)
snap = snap.strip().replace('</', '<\\/')
js = js.replace('</script', '<\\/script')
html = f'''<title>Skills Workspace App</title>
<style>{css}
html,body{{height:100%}} body{{margin:0}}</style>
<body class="bg-bg text-ink font-ui">
<div id="root"></div>
<script type="application/json" id="snapshot">{snap}</script>
<script type="module">{js}</script>
'''
out.write_text(html)
print(out, len(html))
