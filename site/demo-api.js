/* skills-view demo shim: the real app asks a small server for /api/... data.
   On this static demo host, those requests are answered from demo-data.js instead. */
(function () {
  try { if (localStorage.getItem('skills-baby') === null) localStorage.setItem('skills-baby', 'off'); } catch (e) { /* storage blocked */ }
  var real = window.fetch ? window.fetch.bind(window) : null;
  window.fetch = function (input, init) {
    var url = typeof input === 'string' ? input : (input && input.url) || '';
    var m = url.match(/^\/api\/([^?]+)(?:\?(.*))?$/);
    if (!m) return real ? real(input, init) : Promise.reject(new Error('fetch unavailable'));
    var snap = window.__SNAP || {}, key = '/api/' + m[1], body = snap[key];
    if (key === '/api/trace-detail') {
      var id = new URLSearchParams(m[2] || '').get('id');
      body = (body || {})[id] || { error: 'no detail for this demo session' };
    }
    if (body === undefined) body = { error: 'not available in the demo' };
    return Promise.resolve(new Response(JSON.stringify(body), { headers: { 'Content-Type': 'application/json' } }));
  };
})();
