"use strict";

// ============================================================
// 管理面板 SPA 逻辑
// ============================================================

// Token 存储键名
const TOKEN_KEY = "maid_admin_token";
// API 基础路径（同源相对路径）
const API_BASE = "/api/v1/management";

// 全局状态
let token = sessionStorage.getItem(TOKEN_KEY) || "";
let currentRoute = "dashboard";

// === SVG 图标库（内联，无外部依赖） ===
const ICONS = {
  check: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" width="16" height="16"><path d="M20 6L9 17l-5-5"/></svg>',
  edit: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" width="16" height="16"><path d="M11 4H4a2 2 0 00-2 2v14a2 2 0 002 2h14a2 2 0 002-2v-7"/><path d="M18.5 2.5a2.121 2.121 0 013 3L12 15l-4 1 1-4 9.5-9.5z"/></svg>',
  trash: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" width="16" height="16"><polyline points="3 6 5 6 21 6"/><path d="M19 6v14a2 2 0 01-2 2H7a2 2 0 01-2-2V6m3 0V4a2 2 0 012-2h4a2 2 0 012 2v2"/></svg>',
  plus: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" width="16" height="16"><line x1="12" y1="5" x2="12" y2="19"/><line x1="5" y1="12" x2="19" y2="12"/></svg>',
};

// === API 客户端 ===

async function apiGet(path) {
  const resp = await fetch(`${API_BASE}${path}`, {
    headers: { "Authorization": `Bearer ${token}` },
  });
  if (resp.status === 401) {
    // Token 失效，退回登录
    logout();
    throw new Error("认证失败，请重新登录");
  }
  if (!resp.ok) {
    const body = await resp.json().catch(() => ({}));
    throw new Error(body.error || `HTTP ${resp.status}`);
  }
  return resp.json();
}

async function apiWrite(path, method, body) {
  const resp = await fetch(`${API_BASE}${path}`, {
    method,
    headers: {
      "Authorization": `Bearer ${token}`,
      "Content-Type": "application/json",
    },
    body: JSON.stringify(body || {}),
  });
  if (resp.status === 401) { logout(); throw new Error("认证失败"); }
  const data = await resp.json().catch(() => ({}));
  if (resp.status === 501) {
    // 写操作未实现——这是预期的，不是 bug
    throw { expected: true, message: data.error || "写操作暂未实现", hint: data.hint || "" };
  }
  if (!resp.ok) {
    throw new Error(data.error || `HTTP ${resp.status}`);
  }
  return data;
}

// === 工具函数 ===

function esc(s) {
  if (s == null) return "";
  return String(s).replace(/&/g,"&amp;").replace(/</g,"&lt;").replace(/>/g,"&gt;").replace(/"/g,"&quot;");
}

function truncate(s, n) {
  if (!s) return "";
  return s.length > n ? s.slice(0, n) + "…" : s;
}

function timeShort(s) {
  if (!s) return "—";
  // 截取 YYYY-MM-DD HH:MM 部分
  return s.replace("T", " ").slice(0, 16);
}

function toast(msg, type = "info") {
  const el = document.getElementById("toast");
  el.textContent = msg;
  el.className = `toast ${type} show`;
  setTimeout(() => el.classList.remove("show"), 3000);
}

function showLogin(show) {
  document.getElementById("login-page").style.display = show ? "flex" : "none";
  document.getElementById("app").classList.toggle("active", !show);
}

function logout() {
  sessionStorage.removeItem(TOKEN_KEY);
  token = "";
  showLogin(true);
}

// === 路由 ===

const ROUTES = {
  dashboard: { title: "仪表盘", render: renderDashboard },
  inbox: { title: "待确认", render: renderInbox },
  todos: { title: "待办", render: renderTodos },
  memories: { title: "记忆", render: renderMemories },
  rss: { title: "订阅", render: renderRss },
  sessions: { title: "会话", render: renderSessions },
  providers: { title: "模型", render: renderProviders },
  settings: { title: "设置", render: renderSettings },
};

function navigate(route) {
  if (!ROUTES[route]) route = "dashboard";
  currentRoute = route;
  // 更新侧边栏高亮
  document.querySelectorAll(".sidebar-item").forEach(el => {
    el.classList.toggle("active", el.dataset.route === route);
  });
  // 更新标题
  document.getElementById("page-title").textContent = ROUTES[route].title;
  // 渲染内容
  ROUTES[route].render();
}

// === 页面渲染 ===

function renderLoading() {
  document.getElementById("content").innerHTML =
    '<div class="state-box"><div class="spinner"></div>加载中…</div>';
}

function renderError(msg) {
  document.getElementById("content").innerHTML =
    `<div class="state-box error">⚠ ${esc(msg)}</div>`;
}

function renderEmpty(msg) {
  document.getElementById("content").innerHTML =
    `<div class="state-box">${esc(msg || "暂无数据")}</div>`;
}

// --- 仪表盘 ---

async function renderDashboard() {
  renderLoading();
  try {
    const health = await apiGet("/health");
    const [todos, memories, rss, sessions] = await Promise.all([
      apiGet("/todos").catch(() => ({ items: [] })),
      apiGet("/memories").catch(() => ({ items: [] })),
      apiGet("/rss").catch(() => ({ items: [] })),
      apiGet("/sessions").catch(() => ({ items: [] })),
    ]);
    const todoItems = todos.items || [];
    const pending = todoItems.filter(t => t.status === "pending").length;
    const completed = todoItems.filter(t => t.status === "completed").length;

    document.getElementById("content").innerHTML = `
      <div class="stat-grid">
        <div class="stat-card">
          <div class="stat-label">待办总数</div>
          <div class="stat-value">${todoItems.length}</div>
          <div class="stat-meta">未完成 ${pending} · 已完成 ${completed}</div>
        </div>
        <div class="stat-card">
          <div class="stat-label">记忆条目</div>
          <div class="stat-value">${(memories.items||[]).length}</div>
          <div class="stat-meta">跨作用域全量</div>
        </div>
        <div class="stat-card">
          <div class="stat-label">RSS 订阅</div>
          <div class="stat-value">${(rss.items||[]).length}</div>
          <div class="stat-meta">跨作用域全量</div>
        </div>
        <div class="stat-card">
          <div class="stat-label">活跃会话</div>
          <div class="stat-value">${(sessions.items||[]).length}</div>
          <div class="stat-meta">按最近更新排序</div>
        </div>
      </div>
      <div class="card card-pad">
        <div class="stat-label" style="margin-bottom:16px">Provider 状态</div>
        <div class="info-row">
          <span class="info-key">Provider</span>
          <span class="info-val mono">${esc(health.provider || "—")}</span>
        </div>
        <div class="info-row">
          <span class="info-key">Model</span>
          <span class="info-val mono">${esc(health.model || "—")}</span>
        </div>
        <div class="info-row">
          <span class="info-key">Stream</span>
          <span class="info-val">${health.stream ? '<span class="badge ok">启用</span>' : '<span class="badge neutral">关闭</span>'}</span>
        </div>
        <div class="info-row">
          <span class="info-key">上游状态</span>
          <span class="info-val">${renderUpstreamBadge(health.upstream)}</span>
        </div>
        ${health.upstream?.error_summary ? `<div class="info-row"><span class="info-key">错误摘要</span><span class="info-val" style="color:var(--err)">${esc(health.upstream.error_summary)}</span></div>` : ""}
      </div>
    `;
  } catch (e) {
    renderError(e.message);
  }
}

function renderUpstreamBadge(up) {
  if (!up) return '<span class="badge neutral">未知</span>';
  const state = up.state || "unknown";
  const map = {
    healthy: "ok", degraded: "warn", down: "err", unknown: "neutral",
  };
  const cls = map[state] || "neutral";
  const labels = { healthy: "健康", degraded: "降级", down: "异常", unknown: "未知" };
  return `<span class="badge ${cls}">${labels[state] || state}</span>`;
}

// --- 待确认（inbox）---

async function renderInbox() {
  renderLoading();
  try {
    const data = await apiGet("/todos");
    const pending = (data.items || []).filter(t => t.status === "pending");
    if (pending.length === 0) { renderEmpty("没有待确认的待办，一切就绪～"); return; }
    renderTodoTable(pending, true);
  } catch (e) {
    renderError(e.message);
  }
}

// --- 待办 ---

async function renderTodos() {
  renderLoading();
  try {
    const data = await apiGet("/todos");
    const items = data.items || [];
    if (items.length === 0) { renderEmpty("暂无待办"); return; }
    renderTodoTable(items, false);
  } catch (e) {
    renderError(e.message);
  }
}

function renderTodoTable(items, isInbox) {
  const statusMap = {
    pending: { cls: "warn", label: "未完成" },
    completed: { cls: "ok", label: "已完成" },
    cancelled: { cls: "neutral", label: "已取消" },
  };
  document.getElementById("content").innerHTML = `
    <div class="filter-bar">
      <div class="filter-tabs" id="todo-filters">
        <button class="filter-tab ${isInbox ? "" : "active"}" data-filter="all">全部</button>
        <button class="filter-tab ${isInbox ? "active" : ""}" data-filter="pending">未完成</button>
        <button class="filter-tab" data-filter="completed">已完成</button>
        <button class="filter-tab" data-filter="cancelled">已取消</button>
      </div>
      <button class="btn btn-primary" onclick="openTodoDrawer()">${ICONS.plus} 新增待办</button>
    </div>
    <div class="card">
      <div class="table-wrap">
        <table>
          <thead><tr>
            <th>状态</th><th>内容</th><th>作用域</th><th>到期</th><th>重复</th><th style="text-align:right">操作</th>
          </tr></thead>
          <tbody id="todo-tbody"></tbody>
        </table>
      </div>
    </div>
  `;
  renderTodoRows(items, isInbox ? "pending" : "all");
  // 筛选交互
  document.getElementById("todo-filters").addEventListener("click", (e) => {
    if (e.target.dataset.filter) {
      document.querySelectorAll("#todo-filters .filter-tab").forEach(b => b.classList.remove("active"));
      e.target.classList.add("active");
      renderTodoRows(items, e.target.dataset.filter);
    }
  });
}

function renderTodoRows(items, filter) {
  const tbody = document.getElementById("todo-tbody");
  if (!tbody) return;
  const filtered = filter === "all" ? items : items.filter(t => t.status === filter);
  const statusMap = {
    pending: { cls: "warn", label: "未完成" },
    completed: { cls: "ok", label: "已完成" },
    cancelled: { cls: "neutral", label: "已取消" },
  };
  if (filtered.length === 0) {
    tbody.innerHTML = '<tr><td colspan="6" style="text-align:center;color:var(--ink-3);padding:32px">暂无数据</td></tr>';
    return;
  }
  tbody.innerHTML = filtered.map(t => {
    const st = statusMap[t.status] || { cls: "neutral", label: t.status };
    const recKind = t.recurrence_kind && t.recurrence_kind !== "none"
      ? t.recurrence_kind : "—";
    return `<tr>
      <td><span class="badge ${st.cls}">${st.label}</span></td>
      <td class="cell-truncate" title="${esc(t.title)}">${esc(t.title)}</td>
      <td class="cell-mono">${esc(t.scope_key)}</td>
      <td class="cell-mono">${timeShort(t.due_at || t.due_date)}</td>
      <td class="cell-mono">${esc(recKind)}</td>
      <td style="text-align:right">
        <button class="btn btn-ghost btn-sm" onclick="openTodoDrawer('${esc(t.id)}')" title="编辑">${ICONS.edit}</button>
      </td>
    </tr>`;
  }).join("");
}

// --- 记忆 ---

async function renderMemories() {
  renderLoading();
  try {
    const data = await apiGet("/memories");
    const items = data.items || [];
    if (items.length === 0) { renderEmpty("暂无记忆"); return; }
    document.getElementById("content").innerHTML = `
      <div class="filter-bar">
        <div class="filter-tabs" id="mem-filters">
          <button class="filter-tab active" data-filter="all">全部</button>
        </div>
        <button class="btn btn-primary" onclick="openMemoryDrawer()">${ICONS.plus} 新增记忆</button>
      </div>
      <div class="card">
        <div class="table-wrap">
          <table>
            <thead><tr>
              <th>类型</th><th>内容</th><th>作用域</th><th>用户</th><th>时间</th><th style="text-align:right">操作</th>
            </tr></thead>
            <tbody>
              ${items.map(m => `
                <tr>
                  <td><span class="badge info">${esc(m.memory_type)}</span></td>
                  <td class="cell-truncate" title="${esc(m.content)}">${esc(truncate(m.content, 60))}</td>
                  <td class="cell-mono">${esc(m.scope)}</td>
                  <td class="cell-mono">${esc(m.user_id || "—")}</td>
                  <td class="cell-mono">${timeShort(m.created_at)}</td>
                  <td style="text-align:right">
                    <button class="btn btn-ghost btn-sm" onclick="openMemoryDrawer('${esc(m.id)}')" title="编辑">${ICONS.edit}</button>
                  </td>
                </tr>
              `).join("")}
            </tbody>
          </table>
        </table>
      </div>
    `;
  } catch (e) {
    renderError(e.message);
  }
}

// --- RSS ---

async function renderRss() {
  renderLoading();
  try {
    const data = await apiGet("/rss");
    const items = data.items || [];
    if (items.length === 0) { renderEmpty("暂无 RSS 订阅"); return; }
    document.getElementById("content").innerHTML = `
      <div class="filter-bar">
        <div class="filter-tabs" id="rss-filters">
          <button class="filter-tab active" data-filter="all">全部</button>
          <button class="filter-tab" data-filter="enabled">启用</button>
          <button class="filter-tab" data-filter="disabled">禁用</button>
        </div>
        <button class="btn btn-primary" onclick="openRssDrawer()">${ICONS.plus} 新增订阅</button>
      </div>
      <div class="card">
        <div class="table-wrap">
          <table>
            <thead><tr>
              <th>状态</th><th>标题</th><th>URL</th><th>目标</th><th>最近检查</th><th>连续失败</th><th style="text-align:right">操作</th>
            </tr></thead>
            <tbody id="rss-tbody"></tbody>
          </table>
        </table>
      </div>
    `;
    renderRssRows(items, "all");
    document.getElementById("rss-filters").addEventListener("click", (e) => {
      if (e.target.dataset.filter) {
        document.querySelectorAll("#rss-filters .filter-tab").forEach(b => b.classList.remove("active"));
        e.target.classList.add("active");
        renderRssRows(items, e.target.dataset.filter);
      }
    });
  } catch (e) {
    renderError(e.message);
  }
}

function renderRssRows(items, filter) {
  const tbody = document.getElementById("rss-tbody");
  if (!tbody) return;
  const filtered = filter === "all" ? items :
    filter === "enabled" ? items.filter(r => r.enabled) : items.filter(r => !r.enabled);
  if (filtered.length === 0) {
    tbody.innerHTML = '<tr><td colspan="7" style="text-align:center;color:var(--ink-3);padding:32px">暂无数据</td></tr>';
    return;
  }
  tbody.innerHTML = filtered.map(r => {
    const ok = r.enabled && r.consecutive_failures === 0;
    const stCls = ok ? "ok" : r.enabled ? "warn" : "neutral";
    const stLabel = ok ? "正常" : r.enabled ? "异常" : "禁用";
    return `<tr>
      <td><span class="badge ${stCls}">${stLabel}</span></td>
      <td class="cell-truncate" title="${esc(r.title)}">${esc(r.title)}</td>
      <td class="cell-truncate cell-mono" title="${esc(r.url)}">${esc(truncate(r.url, 40))}</td>
      <td class="cell-mono">${esc(r.target_type)}: ${esc(r.target_id)}</td>
      <td class="cell-mono">${timeShort(r.last_checked_at)}</td>
      <td class="cell-mono">${r.consecutive_failures || 0}</td>
      <td style="text-align:right">
        <button class="btn btn-ghost btn-sm" onclick="openRssDrawer('${esc(r.id)}')" title="编辑">${ICONS.edit}</button>
      </td>
    </tr>`;
  }).join("");
}

// --- 会话 ---

async function renderSessions() {
  renderLoading();
  try {
    const data = await apiGet("/sessions");
    const items = data.items || [];
    if (items.length === 0) { renderEmpty("暂无会话"); return; }
    document.getElementById("content").innerHTML = `
      <div class="card">
        <div class="table-wrap">
          <table>
            <thead><tr>
              <th>会话 ID</th><th>平台</th><th>作用域</th><th>用户/群</th><th>消息数</th><th>最近更新</th>
            </tr></thead>
            <tbody>
              ${items.map(s => `
                <tr>
                  <td class="cell-mono" title="${esc(s.session_id)}">${esc(truncate(s.session_id, 24))}</td>
                  <td><span class="badge info">${esc(s.platform)}</span></td>
                  <td class="cell-mono">${esc(s.scope)}</td>
                  <td class="cell-mono">${esc(s.user_id || s.group_id || "—")}</td>
                  <td class="cell-mono">${s.message_count ?? 0}</td>
                  <td class="cell-mono">${timeShort(s.updated_at)}</td>
                </tr>
              `).join("")}
            </tbody>
          </table>
        </table>
      </div>
      <p style="margin-top:12px;font-size:12px;color:var(--ink-3)">
        仅显示会话元数据与消息计数，不含聊天正文与 state_json 等内部状态。
      </p>
    `;
  } catch (e) {
    renderError(e.message);
  }
}

// --- 模型 ---

async function renderProviders() {
  renderLoading();
  try {
    const data = await apiGet("/providers");
    const items = data.items || [];
    if (items.length === 0) { renderEmpty("暂无 Provider"); return; }
    document.getElementById("content").innerHTML = `
      <div class="stat-grid">
        ${items.map(p => `
          <div class="card card-pad">
            <div class="stat-label">Provider</div>
            <div class="stat-value mono" style="font-size:18px">${esc(p.name)}</div>
            <div style="margin:12px 0">
              <div class="info-row">
                <span class="info-key">Model</span>
                <span class="info-val mono">${esc(p.model || "—")}</span>
              </div>
              <div class="info-row">
                <span class="info-key">Stream</span>
                <span class="info-val">${p.stream ? '<span class="badge ok">启用</span>' : '<span class="badge neutral">关闭</span>'}</span>
              </div>
              <div class="info-row">
                <span class="info-key">上游状态</span>
                <span class="info-val">${renderUpstreamBadge(p.upstream)}</span>
              </div>
              ${p.upstream?.fallback_used ? '<div class="info-row"><span class="info-key">Fallback</span><span class="info-val"><span class="badge warn">已使用</span></span></div>' : ""}
              ${p.upstream?.error_summary ? `<div class="info-row"><span class="info-key">错误摘要</span><span class="info-val" style="color:var(--err);font-size:12px">${esc(p.upstream.error_summary)}</span></div>` : ""}
            </div>
          </div>
        `).join("")}
      </div>
    `;
  } catch (e) {
    renderError(e.message);
  }
}

// --- 设置 ---

async function renderSettings() {
  renderLoading();
  try {
    const health = await apiGet("/health");
    document.getElementById("content").innerHTML = `
      <div class="card card-pad" style="max-width:600px">
        <div class="stat-label" style="margin-bottom:16px">管理通路信息</div>
        <div class="info-row">
          <span class="info-key">认证状态</span>
          <span class="info-val"><span class="badge ok">已认证</span></span>
        </div>
        <div class="info-row">
          <span class="info-key">Provider</span>
          <span class="info-val mono">${esc(health.provider || "—")}</span>
        </div>
        <div class="info-row">
          <span class="info-key">Model</span>
          <span class="info-val mono">${esc(health.model || "—")}</span>
        </div>
        <div class="info-row">
          <span class="info-key">上游状态</span>
          <span class="info-val">${renderUpstreamBadge(health.upstream)}</span>
        </div>
      </div>
      <div class="card card-pad" style="max-width:600px;margin-top:16px">
        <div class="stat-label" style="margin-bottom:16px">写操作说明</div>
        <p style="color:var(--ink-2);margin-bottom:12px">
          管理通路当前为<strong>只读模式</strong>。新增/编辑/删除等写操作
          （POST / PATCH / DELETE）统一返回
          <span class="mono" style="color:var(--err)">501 Not Implemented</span>，
          不绕过 CoreService 现有确认流程。
        </p>
        <p style="color:var(--ink-3);font-size:13px">
          请通过聊天指令（/todo、/memory、/rss 等）走原有确认流程完成写操作。
        </p>
      </div>
      <div class="card card-pad" style="max-width:600px;margin-top:16px">
        <div class="stat-label" style="margin-bottom:16px">安全提示</div>
        <p style="color:var(--ink-2);font-size:13px">
          · Token 存储于 sessionStorage，关闭标签页后自动清除。<br>
          · 跨 owner / scope 只读数据已脱敏（ID 保留前 4 字节 + ***）。<br>
          · 会话列表不含聊天正文与 state_json 等内部状态。<br>
          · 记忆列表不返回 source_text（更接近聊天原文的字段）。
        </p>
      </div>
    `;
  } catch (e) {
    renderError(e.message);
  }
}

// === 抽屉（写操作 → 501 提示） ===

function openDrawer(title, bodyHtml) {
  document.getElementById("drawer-title").textContent = title;
  document.getElementById("drawer-body").innerHTML = bodyHtml;
  document.getElementById("scrim").classList.add("show");
  document.getElementById("drawer").classList.add("show");
}

function closeDrawer() {
  document.getElementById("scrim").classList.remove("show");
  document.getElementById("drawer").classList.remove("show");
}

// 写操作抽屉——提交后后端返回 501，前端展示友好提示
function openTodoDrawer(id) {
  const isEdit = !!id;
  openDrawer(isEdit ? "编辑待办" : "新增待办", `
    <div class="form-field">
      <label class="form-label">内容 <span class="req">*</span></label>
      <textarea class="form-textarea" id="todo-title" placeholder="描述需要完成的任务…"></textarea>
    </div>
    <div class="form-row">
      <div class="form-field">
        <label class="form-label">到期日期</label>
        <input class="form-input" id="todo-due" type="date" />
      </div>
      <div class="form-field">
        <label class="form-label">重复周期</label>
        <select class="form-select" id="todo-recurrence">
          <option value="none">不重复</option>
          <option value="daily">每日</option>
          <option value="weekly">每周</option>
          <option value="monthly">每月</option>
        </select>
      </div>
    </div>
    <div class="form-field">
      <label class="form-label">备注（可选）</label>
      <textarea class="form-textarea" id="todo-detail" placeholder="添加附加信息…" style="min-height:48px"></textarea>
    </div>
    <div style="padding:12px;background:var(--surface-2);border-radius:var(--radius);font-size:13px;color:var(--ink-2);margin-top:16px">
      ℹ 写操作当前未实现，保存将返回 501。请通过聊天指令 /todo 完成实际创建。
    </div>
  `);
}

function openMemoryDrawer(id) {
  openDrawer(id ? "编辑记忆" : "新增记忆", `
    <div class="form-field">
      <label class="form-label">内容 <span class="req">*</span></label>
      <textarea class="form-textarea" id="mem-content" placeholder="记忆内容…"></textarea>
    </div>
    <div class="form-field">
      <label class="form-label">类型</label>
      <select class="form-select" id="mem-type">
        <option value="fact">事实</option>
        <option value="preference">偏好</option>
        <option value="event">事件</option>
      </select>
    </div>
    <div style="padding:12px;background:var(--surface-2);border-radius:var(--radius);font-size:13px;color:var(--ink-2);margin-top:16px">
      ℹ 写操作当前未实现，保存将返回 501。请通过聊天指令 /memory 走确认流程。
    </div>
  `);
}

function openRssDrawer(id) {
  openDrawer(id ? "编辑订阅" : "新增订阅", `
    <div class="form-field">
      <label class="form-label">Feed URL <span class="req">*</span></label>
      <input class="form-input" id="rss-url" placeholder="https://example.com/feed.xml" />
    </div>
    <div class="form-row">
      <div class="form-field">
        <label class="form-label">标题</label>
        <input class="form-input" id="rss-title" placeholder="订阅标题" />
      </div>
      <div class="form-field">
        <label class="form-label">目标类型</label>
        <select class="form-select" id="rss-target">
          <option value="private">私聊</option>
          <option value="group">群聊</option>
        </select>
      </div>
    </div>
    <div style="padding:12px;background:var(--surface-2);border-radius:var(--radius);font-size:13px;color:var(--ink-2);margin-top:16px">
      ℹ 写操作当前未实现，保存将返回 501。请通过聊天指令 /rss 完成实际创建。
    </div>
  `);
}

// 抽屉保存——尝试写操作，展示 501 友好提示
async function drawerSave() {
  const route = currentRoute;
  let path, method, body;
  if (route === "todos") { path = "/todos"; method = "POST"; body = {}; }
  else if (route === "memories") { path = "/memories"; method = "POST"; body = {}; }
  else if (route === "rss") { path = "/rss"; method = "POST"; body = {}; }
  else { closeDrawer(); return; }
  try {
    await apiWrite(path, method, body);
    toast("保存成功", "ok");
    closeDrawer();
  } catch (e) {
    if (e.expected) {
      // 501 — 写操作未实现，这是预期行为
      toast(e.hint || "写操作暂未实现，请用聊天指令操作", "info");
    } else {
      toast(e.message || "保存失败", "err");
    }
    closeDrawer();
  }
}

// === 初始化 ===

document.addEventListener("DOMContentLoaded", () => {
  // 登录表单
  document.getElementById("login-form").addEventListener("submit", async (e) => {
    e.preventDefault();
    const input = document.getElementById("admin-token");
    const btn = document.getElementById("login-btn");
    const errEl = document.getElementById("login-error");
    const val = input.value.trim();
    if (!val) { input.classList.add("err"); errEl.classList.add("show"); return; }
    btn.disabled = true;
    btn.textContent = "验证中…";
    errEl.classList.remove("show");
    input.classList.remove("err");
    try {
      // 用输入的 Token 调用 /health 验证
      const resp = await fetch(`${API_BASE}/health`, {
        headers: { "Authorization": `Bearer ${val}` },
      });
      if (resp.status === 200) {
        token = val;
        sessionStorage.setItem(TOKEN_KEY, token);
        showLogin(false);
        navigate("dashboard");
      } else if (resp.status === 401 || resp.status === 403) {
        input.classList.add("err");
        errEl.classList.add("show");
      } else if (resp.status === 404) {
        input.classList.add("err");
        errEl.textContent = "管理通路未启用（ADMIN_MANAGEMENT_TOKEN 未配置）";
        errEl.classList.add("show");
      } else {
        input.classList.add("err");
        errEl.textContent = `服务器异常 (HTTP ${resp.status})`;
        errEl.classList.add("show");
      }
    } catch (err) {
      input.classList.add("err");
      errEl.textContent = `网络错误：${err.message}`;
      errEl.classList.add("show");
    } finally {
      btn.disabled = false;
      btn.textContent = "进入控制台 →";
    }
  });

  // 侧边栏导航
  document.querySelectorAll(".sidebar-item[data-route]").forEach(el => {
    el.addEventListener("click", (e) => {
      e.preventDefault();
      navigate(el.dataset.route);
    });
  });

  // 退出
  document.getElementById("logout-btn").addEventListener("click", (e) => {
    e.preventDefault();
    logout();
  });

  // 抽屉交互
  document.getElementById("drawer-close").addEventListener("click", closeDrawer);
  document.getElementById("drawer-cancel").addEventListener("click", closeDrawer);
  document.getElementById("scrim").addEventListener("click", closeDrawer);
  document.getElementById("drawer-save").addEventListener("click", drawerSave);

  // 如果已有 token，直接进入应用
  if (token) {
    showLogin(false);
    navigate("dashboard");
  } else {
    showLogin(true);
  }
});
