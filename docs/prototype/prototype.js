const screens = {
  library: ['Local API', 'personal / development · dotenv'],
  vault: ['密钥保险箱', '秘密状态与字段绑定'],
  history: ['版本历史', 'Local API · 7 个修订'],
  transfer: ['导入与导出', '预检、冲突与原子提交'],
  interfaces: ['接口中心', 'REST API、MCP 与 Agent Skill'],
  settings: ['设置', '启动、安全、编辑器与数据']
};

const configs = {
  local: ['Local API', 'personal / development · dotenv', 'API_URL=http://127.0.0.1:3000\nAPI_TOKEN=${secret:sec_local_api}\nLOG_LEVEL=debug\nFEATURE_CACHE=true'],
  git: ['Git identity', 'personal · TOML', '[user]\nname = "Lin"\nemail = "lin@example.test"'],
  editor: ['Editor defaults', 'work · JSON · Schema', '{\n  "editor.fontSize": 14,\n  "editor.formatOnSave": true\n}'],
  archive: ['Legacy proxy', 'work · YAML · 已归档', 'proxy:\n  host: 127.0.0.1\n  port: 8080'],
  trash: ['Old notes', 'personal · 纯文本 · 回收站', '此配置将在 7 天后清除。']
};

const revisions = {
  rev_07: ['rev_06 → rev_07', '- API_URL=http://127.0.0.1:8081\n+ API_URL=http://127.0.0.1:3000\n  API_TOKEN=${secret:sec_local_api}\n  LOG_LEVEL=debug'],
  rev_06: ['rev_05 → rev_06', '- API_URL=http://127.0.0.1:3000\n+ API_URL=http://127.0.0.1:8081'],
  rev_05: ['初始导入 → rev_05', '+ API_URL=http://127.0.0.1:3000\n+ LOG_LEVEL=debug']
};

const $ = (selector, root = document) => root.querySelector(selector);
const $$ = (selector, root = document) => [...root.querySelectorAll(selector)];
const title = $('#screen-title');
const subtitle = $('#screen-subtitle');
const toolbar = $('#editor-toolbar');
const main = $('#main');
const listPane = $('#config-pane');
let currentScope = 'active';
let menuTrigger = null;

function setMenu(open) {
  $('#sidebar').classList.toggle('open', open);
  $('#mobile-menu').setAttribute('aria-expanded', String(open));
  if (!open && menuTrigger && document.activeElement.closest('#sidebar')) menuTrigger.focus();
}

function setList(open, focusSearch = false) {
  listPane.classList.toggle('compact-open', open);
  $('#list-toggle').setAttribute('aria-expanded', String(open));
  if (open && focusSearch) setTimeout(() => $('#search').focus(), 0);
}

function openScreen(name, focusMain = true) {
  $$('.screen').forEach(el => el.classList.toggle('active', el.dataset.page === name));
  $$('.nav-link').forEach(el => el.setAttribute('aria-current', el.dataset.screen === name ? 'page' : 'false'));
  title.textContent = screens[name][0];
  subtitle.textContent = screens[name][1];
  toolbar.hidden = name !== 'library';
  $('#list-toggle').hidden = name !== 'library';
  setMenu(false);
  if (name !== 'library') setList(false);
  if (focusMain) main.focus({preventScroll: true});
}

$$('.nav-link').forEach(btn => btn.addEventListener('click', () => openScreen(btn.dataset.screen)));
$('#mobile-menu').addEventListener('click', event => {
  menuTrigger = event.currentTarget;
  setMenu(!$('#sidebar').classList.contains('open'));
});
$('#list-toggle').addEventListener('click', () => setList(!listPane.classList.contains('compact-open'), true));
$('#list-close').addEventListener('click', () => { setList(false); $('#list-toggle').focus(); });

const code = $('#code');
const saveState = $('#save-state');
code.addEventListener('input', () => {
  saveState.textContent = '未保存';
  saveState.style.color = 'var(--color-warning)';
});
$('#save').addEventListener('click', () => {
  saveState.textContent = '已保存 · rev_08';
  saveState.style.color = 'var(--color-success)';
});
$('#validate').addEventListener('click', () => {
  const text = code.value;
  const bad = !text.trim() || text.includes('INVALID') || (subtitle.textContent.includes('dotenv') && text.split('\n').some(line => line && !line.startsWith('#') && !line.includes('=')));
  $('#problem-count').textContent = bad ? '1' : '0';
  $('#problem-panel').innerHTML = bad ? '<div class="problem"><strong>校验失败</strong><span>第 1 行不是有效的 dotenv 键值。使用 KEY=value 后重试。</span></div>' : '没有发现问题。秘密引用保持脱敏。';
  selectTab($('#problem-tab'), '.problem-tab');
});
$('#format').addEventListener('click', () => {
  code.value = code.value.split('\n').map(line => line.trimEnd()).filter(Boolean).join('\n') + '\n';
  saveState.textContent = '未保存';
});

function filterConfigs() {
  const q = $('#search').value.toLowerCase();
  const format = $('#format-filter').value;
  const space = $('#space-filter').value;
  let count = 0;
  $$('.config-item').forEach(item => {
    const scopeMatch = currentScope === 'favorite' ? item.dataset.favorite === 'true' : item.dataset.status === currentScope;
    const show = item.dataset.name.toLowerCase().includes(q) && (format === 'all' || item.dataset.format === format) && (space === 'all' || item.dataset.space === space) && scopeMatch;
    item.hidden = !show;
    if (show) count += 1;
  });
  $('#search-count').textContent = `${count} 个配置`;
}

let searchTimer;
$('#search').addEventListener('input', () => {
  clearTimeout(searchTimer);
  searchTimer = setTimeout(filterConfigs, 250);
});
$('#format-filter').addEventListener('change', filterConfigs);
$('#space-filter').addEventListener('change', filterConfigs);
$$('.scope-filter').forEach(btn => btn.addEventListener('click', () => {
  currentScope = btn.dataset.scope;
  $$('.scope-filter').forEach(el => el.setAttribute('aria-pressed', String(el === btn)));
  filterConfigs();
}));
$$('.config-item').forEach(item => item.addEventListener('click', () => {
  const data = configs[item.dataset.config];
  $$('.config-item').forEach(el => el.setAttribute('aria-current', String(el === item)));
  title.textContent = data[0];
  subtitle.textContent = data[1];
  code.value = data[2];
  code.readOnly = item.dataset.status !== 'active';
  saveState.textContent = code.readOnly ? '只读' : '已保存';
  setList(false);
  code.focus();
}));

function selectTab(tab, selector) {
  $$(selector).forEach(item => {
    const selected = item === tab;
    item.setAttribute('aria-selected', String(selected));
    item.tabIndex = selected ? 0 : -1;
    const panel = document.getElementById(item.getAttribute('aria-controls'));
    if (panel) panel.hidden = !selected;
  });
}

function enableTabs(selector) {
  const tabs = $$(selector);
  tabs.forEach((tab, index) => {
    tab.addEventListener('click', () => selectTab(tab, selector));
    tab.addEventListener('keydown', event => {
      if (!['ArrowLeft', 'ArrowRight', 'Home', 'End'].includes(event.key)) return;
      event.preventDefault();
      const next = event.key === 'Home' ? 0 : event.key === 'End' ? tabs.length - 1 : (index + (event.key === 'ArrowRight' ? 1 : -1) + tabs.length) % tabs.length;
      selectTab(tabs[next], selector);
      tabs[next].focus();
    });
  });
}

enableTabs('.problem-tab');
enableTabs('.interface-tab');
$$('.revision').forEach(btn => btn.addEventListener('click', () => {
  $$('.revision').forEach(el => el.setAttribute('aria-pressed', String(el === btn)));
  const value = revisions[btn.dataset.revision];
  $('#diff-title').textContent = value[0];
  $('#diff-content').textContent = value[1];
}));

$$('.secret-action').forEach(btn => btn.addEventListener('click', () => {
  $('#secret-title').textContent = `${btn.textContent} ${btn.dataset.field}`;
  $('#secret-value').value = '';
  $('#secret-value').removeAttribute('aria-invalid');
  $('#secret-help').textContent = '值只发送给本地受保护写入流程。';
  $('#secret-help').style.color = '';
  $('#secret-dialog').showModal();
  setTimeout(() => $('#secret-value').focus(), 0);
}));
$('#secret-value').addEventListener('input', event => {
  if (!event.target.value) return;
  event.target.removeAttribute('aria-invalid');
  $('#secret-help').textContent = '值只发送给本地受保护写入流程。';
  $('#secret-help').style.color = '';
});
$('#save-secret').addEventListener('click', event => {
  if ($('#secret-value').value) return;
  event.preventDefault();
  $('#secret-value').setAttribute('aria-invalid', 'true');
  $('#secret-help').textContent = '新秘密为空。输入值后再保存。';
  $('#secret-help').style.color = 'var(--color-error)';
});
$('#lock-all').addEventListener('click', () => { $('#announcer').textContent = '秘密已锁定'; });
$('#restore-version').addEventListener('click', () => showToast('恢复需要确认；原型未修改历史。', '关闭'));

function setImportStep(step) {
  $$('.step').forEach(el => el.classList.toggle('current', el.dataset.step === String(step)));
}
$('#start-import').addEventListener('click', () => {
  $('#import-workflow').hidden = false;
  $('#import-result').hidden = true;
  $('#import-select').hidden = false;
  $('#import-conflicts').hidden = true;
  setImportStep(1);
});
$('#cancel-import').addEventListener('click', () => { $('#import-workflow').hidden = true; });
$('#run-preflight').addEventListener('click', () => {
  setImportStep(3);
  $('#import-select').hidden = true;
  $('#import-conflicts').hidden = false;
});
$('#back-import').addEventListener('click', () => {
  setImportStep(1);
  $('#import-select').hidden = false;
  $('#import-conflicts').hidden = true;
});
$('#commit-import').addEventListener('click', () => { setImportStep(4); $('#confirm-dialog').showModal(); });
$('#confirm-import').addEventListener('click', () => {
  setTimeout(() => {
    $('#import-workflow').hidden = true;
    $('#import-result').hidden = false;
    $('#announcer').textContent = '导入完成：创建 1 项，替换 1 项，跳过 1 项';
  }, 0);
});
$('#export').addEventListener('click', () => showToast('原型不会写入文件。生产版将创建普通脱敏导出。', '关闭'));

$('#rest-toggle').addEventListener('change', event => {
  $('#announcer').textContent = event.target.checked ? 'REST API 已在原型中标记为启用' : 'REST API 已关闭';
});
$('#rotate-token').addEventListener('click', () => showToast('轮换会让旧 token 失效。原型未执行轮换。', '关闭'));
$('#autostart').addEventListener('change', event => {
  event.target.parentElement.lastChild.textContent = event.target.checked ? '当前系统状态：开启' : '当前系统状态：关闭';
});
$('#backup').addEventListener('click', () => showToast('原型不会创建备份。', '关闭'));

$$('.command-item').forEach(btn => btn.addEventListener('click', () => {
  $('#command-dialog').close();
  openScreen(btn.dataset.command);
  if (btn.dataset.command === 'transfer') $('#start-import').focus();
}));
$('#close-command').addEventListener('click', () => { $('#command-dialog').close(); });

function showToast(message, action) {
  $('#toast-text').textContent = message;
  $('#toast-action').textContent = action;
  $('#toast').classList.add('show');
  setTimeout(() => $('#toast').classList.remove('show'), 5000);
}
$('#toast-action').addEventListener('click', () => { $('#toast').classList.remove('show'); });

document.addEventListener('keydown', event => {
  const mod = event.ctrlKey || event.metaKey;
  if (mod && event.shiftKey && event.key.toLowerCase() === 'p') {
    event.preventDefault();
    $('#command-dialog').showModal();
    setTimeout(() => $('.command-item').focus(), 0);
  } else if (mod && event.key.toLowerCase() === 'k') {
    event.preventDefault();
    openScreen('library', false);
    if (matchMedia('(max-width: 60rem)').matches) setList(true, true);
    else $('#search').focus();
  }
  if (mod && event.key.toLowerCase() === 's') {
    event.preventDefault();
    if ($('[data-page="library"]').classList.contains('active')) $('#save').click();
  }
  if (event.key === 'Escape') { setMenu(false); setList(false); }
});

filterConfigs();
