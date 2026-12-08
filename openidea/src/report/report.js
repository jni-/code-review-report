(function () {
  'use strict';

  var KEYWORDS = ('abstract assert boolean break byte case catch char class const continue default do double else enum ' +
    'extends final finally float for goto if implements import instanceof int interface long native new package ' +
    'private protected public return short static strictfp super switch synchronized this throw throws transient ' +
    'try void volatile while fun val var when object companion override data sealed open lateinit suspend inline ' +
    'is in as internal init constructor typealias reified out vararg by null true false').split(' ');

  function escapeHtml(s) {
    return s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');
  }

  function span(cls, text) {
    return '<span class="tok-' + cls + '">' + escapeHtml(text) + '</span>';
  }

  function highlightCodeLine(line, inBlock) {
    var out = '';
    var i = 0;
    while (i < line.length) {
      if (inBlock) {
        var end = line.indexOf('*/', i);
        if (end === -1) { out += span('cmt', line.slice(i)); i = line.length; }
        else { out += span('cmt', line.slice(i, end + 2)); i = end + 2; inBlock = false; }
        continue;
      }
      var rest = line.slice(i);
      var m;
      if (rest.lastIndexOf('/*', 0) === 0) { inBlock = true; continue; }
      if (rest.lastIndexOf('//', 0) === 0) { out += span('cmt', rest); i = line.length; continue; }
      if ((m = rest.match(/^"(?:[^"\\]|\\.)*(?:"|$)/))) { out += span('str', m[0]); i += m[0].length; continue; }
      if ((m = rest.match(/^'(?:[^'\\]|\\.)*(?:'|$)/))) { out += span('str', m[0]); i += m[0].length; continue; }
      if ((m = rest.match(/^@[A-Za-z_][A-Za-z0-9_]*/))) { out += span('ann', m[0]); i += m[0].length; continue; }
      if ((m = rest.match(/^[A-Za-z_][A-Za-z0-9_]*/))) {
        out += KEYWORDS.indexOf(m[0]) !== -1 ? span('kw', m[0]) : escapeHtml(m[0]);
        i += m[0].length;
        continue;
      }
      if ((m = rest.match(/^[0-9][0-9_.xXbLfa-fA-F]*/))) { out += span('num', m[0]); i += m[0].length; continue; }
      out += escapeHtml(rest.charAt(0));
      i += 1;
    }
    return { html: out, inBlock: inBlock };
  }

  function highlightXmlLine(line, inBlock) {
    var out = '';
    var i = 0;
    while (i < line.length) {
      if (inBlock) {
        var end = line.indexOf('-->', i);
        if (end === -1) { out += span('cmt', line.slice(i)); i = line.length; }
        else { out += span('cmt', line.slice(i, end + 3)); i = end + 3; inBlock = false; }
        continue;
      }
      var rest = line.slice(i);
      var m;
      if (rest.lastIndexOf('<!--', 0) === 0) { inBlock = true; continue; }
      if ((m = rest.match(/^<\/?[A-Za-z0-9:_-]+/))) { out += span('kw', m[0]); i += m[0].length; continue; }
      if ((m = rest.match(/^"[^"]*(?:"|$)/))) { out += span('str', m[0]); i += m[0].length; continue; }
      if ((m = rest.match(/^[A-Za-z0-9:_-]+=/))) { out += span('ann', m[0]); i += m[0].length; continue; }
      out += escapeHtml(rest.charAt(0));
      i += 1;
    }
    return { html: out, inBlock: inBlock };
  }

  function highlightCode(text, lang) {
    var lines = text.split('\n');
    var inBlock = false;
    return lines.map(function (line) {
      if (lang === 'plain') { return escapeHtml(line); }
      var r = lang === 'xml' ? highlightXmlLine(line, inBlock) : highlightCodeLine(line, inBlock);
      inBlock = r.inBlock;
      return r.html;
    });
  }

  function renderSnippet(data) {
    var text = data.textContent;
    var first = parseInt(data.getAttribute('data-first-line'), 10) || 1;
    var hlStart = parseInt(data.getAttribute('data-hl-start'), 10) || -1;
    var hlEnd = parseInt(data.getAttribute('data-hl-end'), 10) || -1;
    var lines = highlightCode(text, data.getAttribute('data-lang'));
    var html = '<div class="code-block">';
    for (var idx = 0; idx < lines.length; idx++) {
      var n = first + idx;
      var cls = (n >= hlStart && n <= hlEnd) ? ' hl' : '';
      html += '<div class="cl' + cls + '"><span class="ln">' + n + '</span><span class="lc">' + (lines[idx] || '&nbsp;') + '</span></div>';
    }
    return html + '</div>';
  }

  var panel = document.getElementById('snippet-panel');
  var panelFile = document.getElementById('panel-file');
  var panelCode = document.getElementById('panel-code');
  var panelUnpin = document.getElementById('panel-unpin');
  var pinned = null;

  function panelVisible() {
    return panel && panel.offsetParent !== null;
  }

  function showInPanel(row) {
    var data = row.querySelector('.snip-data');
    if (!data) { return; }
    panelFile.textContent = data.getAttribute('data-file') + ' : ' + data.getAttribute('data-range');
    panelCode.innerHTML = renderSnippet(data);
    var hl = panelCode.querySelector('.cl.hl');
    if (hl) { panelCode.scrollTop = Math.max(0, hl.offsetTop - panelCode.clientHeight / 2); }
  }

  function unpin() {
    if (pinned) { pinned.classList.remove('pinned'); pinned = null; }
    panelUnpin.hidden = true;
  }

  panelUnpin.addEventListener('click', unpin);

  var rows = document.querySelectorAll('li.has-snippet');
  rows.forEach(function (row) {
    row.addEventListener('mouseenter', function () {
      if (!pinned && panelVisible()) { showInPanel(row); }
    });
    row.addEventListener('click', function (event) {
      if (event.target.closest('a')) { return; }
      if (panelVisible()) {
        if (pinned === row) { unpin(); return; }
        unpin();
        pinned = row;
        row.classList.add('pinned');
        panelUnpin.hidden = false;
        showInPanel(row);
      } else {
        var inline = row.querySelector('.snippet-inline');
        var data = row.querySelector('.snip-data');
        if (!inline || !data) { return; }
        if (inline.hidden) {
          inline.innerHTML = renderSnippet(data);
          inline.hidden = false;
        } else {
          inline.hidden = true;
        }
      }
    });
  });

  // Tag filters (built from the tags present in the document, like v1)
  var filters = document.getElementById('filters');
  var tags = [];
  document.querySelectorAll('[data-tag]').forEach(function (el) {
    var tag = el.getAttribute('data-tag');
    if (tag && tags.indexOf(tag) === -1) { tags.push(tag); }
  });
  if (tags.length > 0) {
    var allChip = document.createElement('button');
    allChip.className = 'chip selected';
    allChip.textContent = 'Tous';
    allChip.setAttribute('data-filter', '');
    filters.appendChild(allChip);
    tags.forEach(function (tag) {
      var chip = document.createElement('button');
      chip.className = 'chip';
      chip.textContent = tag + 's';
      chip.setAttribute('data-filter', tag);
      filters.appendChild(chip);
    });
    filters.addEventListener('click', function (event) {
      var chip = event.target.closest('.chip');
      if (!chip) { return; }
      filters.querySelectorAll('.chip').forEach(function (c) { c.classList.remove('selected'); });
      chip.classList.add('selected');
      var filter = chip.getAttribute('data-filter');
      document.querySelectorAll('[data-tag]').forEach(function (el) {
        el.classList.toggle('hidden-by-filter', filter !== '' && el.getAttribute('data-tag') !== filter);
      });
    });
  }

  // Fold / unfold all file cards
  document.getElementById('fold-all').addEventListener('click', function () {
    document.querySelectorAll('.file-card').forEach(function (d) { d.open = false; });
  });
  document.getElementById('unfold-all').addEventListener('click', function () {
    document.querySelectorAll('.file-card').forEach(function (d) { d.open = true; });
  });

  // Scroll to top
  var toTop = document.getElementById('to-top');
  window.addEventListener('scroll', function () {
    toTop.classList.toggle('visible', window.scrollY > 300);
  });
  toTop.addEventListener('click', function () {
    window.scrollTo({ top: 0, behavior: 'smooth' });
  });
})();