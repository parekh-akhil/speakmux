/* Tiny runtime for the speakmux design mockup pages.
   Each page holds a template tree (JSON) and a Component class.
   This file renders the template with the component's values and
   re-renders in place when the component calls setState. */
(function () {
  'use strict';
  var SVG_NS = 'http://www.w3.org/2000/svg';
  var ATTR_CASE = { viewbox: 'viewBox' };
  var HOLE = /\{\{\s*([^}]*?)\s*\}\}/g;
  var THEME_KEY = 'speakmux-mockup-theme';

  function DCLogic(props) { this.props = props || {}; this.state = {}; }
  DCLogic.prototype.setState = function (patch) {
    if (typeof patch === 'function') patch = patch(this.state, this.props);
    this.state = Object.assign({}, this.state, patch);
    schedule();
  };
  window.DCLogic = DCLogic;

  var comp = null, root = null, tree = null, queued = false;

  function schedule() {
    if (queued) return;
    queued = true;
    Promise.resolve().then(function () { queued = false; render(); });
  }

  function lookup(path, scope) {
    if (path === 'true') return true;
    if (path === 'false') return false;
    var parts = path.split('.');
    var v = scope[parts[0]];
    for (var i = 1; i < parts.length && v != null; i++) v = v[parts[i]];
    return v;
  }

  function interp(str, scope) {
    var m = /^\{\{\s*([^}]*?)\s*\}\}$/.exec(str);
    if (m) return { raw: true, v: lookup(m[1], scope) };
    return { raw: false, v: str.replace(HOLE, function (_, p) { var x = lookup(p, scope); return x == null ? '' : String(x); }) };
  }

  /* Expand the template into virtual nodes: {t, ns, a, on, p, c} or {x: text}. */
  function expand(node, scope, ns, out) {
    if (typeof node === 'string') {
      if (node.indexOf('{{') < 0) { out.push({ x: node }); return; }
      var t = interp(node, scope);
      out.push({ x: t.raw ? str(t.v) : t.v });
      return;
    }
    var tag = node[0], attrs = node[1], kids = node[2];
    if (tag === 'sc-if') {
      if (interp(attrs.value, scope).v) expandAll(kids, scope, ns, out);
      return;
    }
    if (tag === 'sc-for') {
      var list = interp(attrs.list, scope).v || [];
      for (var i = 0; i < list.length; i++) {
        var s = Object.create(scope);
        s[attrs.as] = list[i];
        expandAll(kids, s, ns, out);
      }
      return;
    }
    var myNs = tag === 'svg' ? SVG_NS : ns;
    var vn = { t: tag, ns: myNs, a: {}, on: {}, p: {}, c: [] };
    for (var k in attrs) {
      if (k.indexOf('hint-') === 0) continue;
      var r = interp(attrs[k], scope), v = r.v;
      if (k.slice(0, 2) === 'on') {
        var ev = k === 'onchange' && !isToggle(tag, attrs) ? 'input' : k.slice(2);
        vn.on[ev] = typeof v === 'function' ? v : null;
        continue;
      }
      if (k === 'defaultchecked') { vn.dc = !!v; continue; }
      if ((k === 'value' && (tag === 'input' || tag === 'textarea' || tag === 'select')) || k === 'checked') {
        vn.p[k] = v; continue;
      }
      if (v === false || v == null) continue;
      vn.a[ATTR_CASE[k] || k] = v === true ? '' : String(v);
    }
    expandAll(kids, scope, myNs, vn.c);
    out.push(vn);
  }
  function str(v) { return v == null ? '' : String(v); }
  function isToggle(tag, attrs) {
    return tag === 'select' || (tag === 'input' && /^(checkbox|radio)$/.test(attrs.type || ''));
  }
  function expandAll(kids, scope, ns, out) { for (var i = 0; i < kids.length; i++) expand(kids[i], scope, ns, out); }

  function create(vn) {
    if ('x' in vn) return document.createTextNode(vn.x);
    var el = vn.ns ? document.createElementNS(vn.ns, vn.t) : document.createElement(vn.t);
    for (var i = 0; i < vn.c.length; i++) el.appendChild(create(vn.c[i]));
    update(el, vn, true);
    return el;
  }

  function update(el, vn, fresh) {
    var a = vn.a, old = el.attributes;
    for (var i = old.length - 1; i >= 0; i--) if (!(old[i].name in a)) el.removeAttribute(old[i].name);
    for (var k in a) if (el.getAttribute(k) !== a[k]) el.setAttribute(k, a[k]);
    var evs = el.__dcEvents || {};
    for (var e in evs) if (!(e in vn.on)) el['on' + e] = null;
    for (var e2 in vn.on) el['on' + e2] = vn.on[e2];
    el.__dcEvents = vn.on;
    if (fresh && vn.dc) el.checked = true;
    if ('checked' in vn.p) el.checked = !!vn.p.checked;
    if ('value' in vn.p) {
      var want = str(vn.p.value);
      if (vn.t === 'select') setTimeout(function () { if (el.value !== want) el.value = want; });
      else if (el.value !== want) el.value = want;
    }
  }

  function same(el, vn) {
    if ('x' in vn) return el.nodeType === 3;
    return el.nodeType === 1 && el.localName === vn.t && (el.namespaceURI === SVG_NS) === (vn.ns === SVG_NS);
  }

  function patch(parent, vns) {
    var kids = parent.childNodes;
    for (var i = 0; i < vns.length; i++) {
      var vn = vns[i], el = kids[i];
      if (!el) { parent.appendChild(create(vn)); continue; }
      if (!same(el, vn)) { parent.replaceChild(create(vn), el); continue; }
      if ('x' in vn) { if (el.data !== vn.x) el.data = vn.x; continue; }
      patch(el, vn.c);
      update(el, vn, false);
    }
    while (kids.length > vns.length) parent.removeChild(parent.lastChild);
  }

  function render() {
    var vals = comp.renderVals();
    var out = [];
    expandAll(tree, vals, null, out);
    patch(root, out);
    try { if (comp.state.theme) sessionStorage.setItem(THEME_KEY, comp.state.theme); } catch (e) { /* storage blocked */ }
  }

  window.addEventListener('DOMContentLoaded', function () {
    tree = JSON.parse(document.getElementById('dc-template').textContent);
    root = document.getElementById('dc-root');
    /* global Component */
    comp = new Component({});
    try {
      var saved = sessionStorage.getItem(THEME_KEY);
      if (saved) comp.state = Object.assign({}, comp.state, { theme: saved });
    } catch (e) { /* storage blocked */ }
    render();
    if (typeof comp.componentDidMount === 'function') comp.componentDidMount();
  });
})();
