# 管理面板设计稿（Stitch 生成）

这一组 HTML + PNG 是用 Google Stitch（`GEMINI_3_PRO`）生成的「小女仆机器人」管理控制台设计稿。设计稿本身不含真实后端逻辑，表单/按钮均为前端占位，最终接入时需替换为受控管理 REST 接口。

## 来源

- Stitch 项目：`Maid Bot Admin Console`（`projects/10885046531029065092`，PRIVATE，OWNER: origin652）
- 设计系统：`assets/e2f195ea24c04c14a7baefc7343ab975`（warm maid aesthetic，apricot-coral #E8936A 主色）
- 上游设计文档：`../DESIGN.md`

## 目录

| 目录 | 屏 | Stitch screen id |
|---|---|---|
| `01-login/` | Login — 小女仆 · Console | `1d585910…` |
| `02-dashboard-long/` | 仪表盘（长 prompt 版） | `c7d0e3fd…` |
| `02-dashboard-trim/` | 仪表盘（精简 prompt 版） | `d868e194…` |
| `03-inbox/` | 待确认收件箱 | `0c4f9778…` |
| `04-todos/` | 待办 | `0418605a…` |
| `05-memories/` | 记忆 | `5e544096…` |
| `06-rss/` | 订阅 | `057ec78f…` |
| `07-sessions/` | 会话 | `29eeefb4…` |
| `08-providers/` | 模型与 Provider | `f2928fd5…` |
| `09-settings/` | 设置 | `11228c63…` |

每屏含 `*.html`（Tailwind CDN 渲染 + 内联设计令牌配置）和 `*.png`（Stitch 服务端截图）。

## 注意

- HTML 通过 `<script src="https://cdn.tailwindcss.com">` 在浏览器侧即时渲染，离线打开会样式缺字体/色板。本地预览建议起一个静态服务器（`python -m http.server`）。
- 截图为静态图，仅用于快速核对；交互、动效、抽屉滑入以 HTML 为准。
- `02-dashboard-*` 有两版（一长一短 prompt），二选一作为最终仪表盘，删除另一版。
- 表单提交动作为占位（如登录页写死 `token === 'demo'`），接入后端前不可用。
- 不把本目录的任何文件嵌入或发布进正式 release 二进制；当前 `runtime/static/index.html` 仍是唯一编译进 `qq-maid-bot` 的控制台页面。