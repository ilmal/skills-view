# Static landing page + demo. Build from the repo root:
#   docker build -f site/Dockerfile -t skills-view-site .
# The demo runs the real dashboard UI (dashboard/static/workspace.js) on demo-data.js.
FROM nginxinc/nginx-unprivileged:1.27-alpine
COPY site/nginx.conf /etc/nginx/conf.d/default.conf
COPY site/index.html site/demo.html site/demo-api.js site/demo-data.js site/app.css /usr/share/nginx/html/
COPY dashboard/static/workspace.js /usr/share/nginx/html/app.js
COPY dashboard/static/d3.min.js /usr/share/nginx/html/d3.min.js
