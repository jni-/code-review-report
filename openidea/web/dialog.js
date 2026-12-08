// The comment dialogs. The plugin answers `ready` with what to show
// (DialogInit in src/dialogs.rs); `submit` sends the answer back.
//
// Modes, as the IntelliJ dialogs behave:
// - line: a one-line comment that filters the predefined comments; Up/Down
//   move in the list, Enter (or a double click) on one fills the comment,
//   Enter in the comment confirms.
// - choose: the repeated comments, filtered by the field; a click picks one,
//   Enter or a double click confirms it.
// - text: a multi-line comment; Ctrl+Enter confirms.
// Ctrl+I toggles "important" in every mode; Escape cancels.
(function () {
  'use strict';

  var form = document.getElementById('form');
  var subtitle = document.getElementById('subtitle');
  var comment = document.getElementById('comment');
  var text = document.getElementById('text');
  var choicesBox = document.getElementById('choices-box');
  var choicesTitle = document.getElementById('choices-title');
  var list = document.getElementById('choices');
  var info = document.getElementById('info');
  var importantBox = document.getElementById('important-box');
  var important = document.getElementById('important');
  var ok = document.getElementById('ok');

  var mode = null;
  var choices = [];   // [{ key, label }] from the plugin
  var shown = [];     // the choices passing the filter
  var active = -1;    // index in `shown`
  var chosen = null;  // key of the chosen repeated comment

  function send(message) { openidea.postMessage(JSON.stringify(message)); }
  function close() { openidea.dialog.close(); }

  // Every word of the filter, in any order and case (FuzzyFilter in Kotlin).
  function matches(label, filter) {
    var lower = label.toLowerCase();
    return filter.split(' ').every(function (word) { return lower.indexOf(word.toLowerCase()) !== -1; });
  }

  function renderChoices() {
    var filter = comment.value;
    shown = filter ? choices.filter(function (c) { return matches(c.label, filter); }) : choices.slice();
    active = Math.min(active, shown.length - 1);
    list.textContent = '';
    shown.forEach(function (choice, index) {
      var row = document.createElement('div');
      row.className = 'choice' + (index === active ? ' active' : '');
      row.setAttribute('role', 'option');
      row.textContent = choice.label;
      row.title = choice.label;
      row.addEventListener('click', function () { select(index); });
      row.addEventListener('dblclick', function () { select(index); pick(); });
      list.appendChild(row);
    });
  }

  function select(index) {
    active = index;
    Array.prototype.forEach.call(list.children, function (row, i) { row.classList.toggle('active', i === active); });
    if (list.children[active]) { list.children[active].scrollIntoView({ block: 'nearest' }); }
    if (mode === 'choose' && shown[active]) {
      chosen = shown[active].key;
      info.textContent = 'Adding for comment: ' + shown[active].label;
    }
    update();
  }

  function move(step) {
    var next = active + step;
    if (next >= 0 && next < shown.length) { select(next); list.focus(); }
  }

  // Enter or a double click on a choice.
  function pick() {
    var choice = shown[active];
    if (!choice) { return; }
    if (mode === 'line') {
      comment.value = choice.label;
      renderChoices();
      comment.focus();
      update();
    } else {
      submit();
    }
  }

  function value() { return mode === 'text' ? text.value : comment.value; }

  function update() {
    ok.disabled = mode === 'choose' ? chosen === null : value().trim() === '';
  }

  function submit() {
    if (ok.disabled) { return; }
    if (mode === 'choose') {
      send({ type: 'submit', choice: chosen });
    } else {
      send({ type: 'submit', text: value(), important: important.checked });
    }
    close();
  }

  function init(message) {
    mode = message.mode;
    choices = message.choices || [];
    subtitle.textContent = message.subtitle;
    choicesTitle.textContent = message.choicesTitle;
    important.checked = !!message.important;

    var isText = mode === 'text';
    text.hidden = !isText;
    comment.hidden = isText;
    // OpenIDEA's page can't focus a field before the user clicks; it sends
    // the keys typed meanwhile to the `autofocus` field, so it must be the
    // visible one.
    text.toggleAttribute('autofocus', isText);
    comment.toggleAttribute('autofocus', !isText);
    choicesBox.hidden = isText;
    importantBox.hidden = mode === 'choose';
    comment.setAttribute('placeholder', mode === 'choose' ? 'Filter' : '');
    if (isText) {
      text.value = message.text || '';
      text.focus();
    } else {
      comment.value = mode === 'line' ? (message.text || '') : '';
      active = -1;
      chosen = null;
      info.textContent = '';
      renderChoices();
      comment.focus();
    }
    update();
  }

  openidea.onMessage(function (data) {
    var message = typeof data === 'string' ? JSON.parse(data) : data;
    if (message && message.type === 'init') { init(message); }
  });

  comment.addEventListener('input', function () {
    if (mode === 'choose') { chosen = null; info.textContent = ''; active = -1; }
    renderChoices();
    update();
  });
  comment.addEventListener('keydown', function (event) {
    if (event.key === 'ArrowDown') { event.preventDefault(); move(1); }
    if (event.key === 'ArrowUp') { event.preventDefault(); move(-1); }
  });
  text.addEventListener('input', update);
  text.addEventListener('keydown', function (event) {
    if (event.key === 'Enter' && (event.ctrlKey || event.metaKey)) { event.preventDefault(); submit(); }
  });
  list.addEventListener('keydown', function (event) {
    if (event.key === 'ArrowDown') { event.preventDefault(); move(1); }
    if (event.key === 'ArrowUp') { event.preventDefault(); move(-1); }
    if (event.key === 'Enter') { event.preventDefault(); pick(); }
  });
  document.addEventListener('keydown', function (event) {
    if (event.key.toLowerCase() === 'i' && (event.ctrlKey || event.metaKey)) {
      // Kept from the IDE in every mode; choose mode has no "important".
      event.preventDefault();
      if (mode !== 'choose') { important.checked = !important.checked; }
    }
  });
  form.addEventListener('submit', function (event) { event.preventDefault(); submit(); });
  document.getElementById('cancel').addEventListener('click', close);

  send({ type: 'ready' });
})();
