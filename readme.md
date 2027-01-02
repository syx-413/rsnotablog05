# rsnotablog

[![Rust](https://img.shields.io/badge/Made%20with-Rust-orange?style=flat-square&logo=rust)](https://www.rust-lang.org/)
[![License](https://img.shields.io/badge/license-MIT-blue?style=flat-square)](LICENSE)

**rsnotablog** 是一个基于 Rust 编写的高性能静态博客生成器，专为 Notion 用户打造。它能将你的 Notion 页面无缝转换为极简、美观且响应式的静态网站。

它是原版 Node.js [notablog](https://github.com/dragonman225/notablog) 的 Rust 重构与增强版，旨在提供极致的构建速度和零依赖的部署体验。

## ✨ 核心特性

- **🚀 极速构建**：利用 Rust 的异步并发能力，秒级生成大量静态页面。
- **📝 Notion 驱动**：直接使用 Notion 作为 CMS，享受“所见即所得”的写作体验。
- **🎨 完美复刻**：内置经典的 `pure-ejs` 主题，保留优雅的排版和交互。
- **🧩 全面支持**：
    - **排版**：标题、列表、引用、分割线、加粗/斜体/下划线。
    - **交互**：Callout 提示框、Toggle 折叠列表（支持嵌套）。
    - **媒体**：图片、视频 (Video)、音频 (Audio)、PDF 预览、文件下载。
    - **嵌入**：支持 Bookmark 书签卡片、通用 Embed（如 YouTube/Bilibili iframe）。
    - **学术**：集成 **KaTeX**，完美渲染块级和行内数学公式。
    - **代码**：集成 **Prism.js**，支持多种编程语言的高亮显示。
- **🏷️ 标签系统**：自动提取文章标签，生成独立的标签分类页面。
- **💬 评论系统**：匿名留言，访客无需注册或登录，昵称选填。
- **📱 响应式设计**：完美适配移动端和桌面端阅读。

## 🚀 快速开始

### 1. 准备工作

安装 [Rust](https://www.rust-lang.org/tools/install)（Cargo）和 Node.js 22。字体及图片优化还需要 Python 3.12 或更高版本。

### 2. 配置 Notion

1.  Duplicate [这个 Notion 模板](https://www.notion.so/b6fcf809ca5047b89f423948dce013a0) 到你的工作区。
2.  创建一个 Notion Integration，并获取 `Internal Integration Token`。
3.  在 Notion 中将该数据库 Share 给你的 Integration。
4.  用环境变量 `NOTION_TOKEN` 和 `DATABASE_ID` 指定 Integration 令牌和数据库 ID。GitHub Actions 使用同名仓库 Secrets。请勿将令牌提交到仓库。

### 3. 运行生成

首次构建时在项目根目录安装依赖。以下命令适用于 Linux 和 macOS。

```bash
npm ci --ignore-scripts
python3 -m venv target/asset-venv
target/asset-venv/bin/python -m pip install -r scripts/requirements-assets.txt
```

每次生成后编译电路图并检查链接。

```bash
cargo run --locked && npm run circuits && python3 scripts/check-links.py --manifest
```

#### 站内链接和归档

生成器先分页读取已发布文章并递归收集子页，再根据 Notion ID 解析文章、子页、标题和内容块的相对链接。找不到公开目标时保留原 Notion 链接。仅在归档里存在的标签会显示为链接，关闭 `inList` 的文章不会因标签被加入列表。

`scripts/check-links.py --manifest` 按本次生成的 `target/site-pages.json` 检查站内链接、锚点、图片和缩略图。省略 `--manifest` 会扫描整个 `public/`，包括以往构建留下的文件。

#### 增量缓存与资源优化

- 每次读取最新页面元数据。编辑时间未变时从 `target/notion-blocks/v1/` 复用内容块列表，重新渲染模板、目录和链接。包含子页面、同步块或临时签名文件的列表会重新请求。需要忽略内容缓存时运行 `NOTION_FORCE_REFRESH=1 cargo run --locked`。
- 内容缓存包含 Notion 原始数据，仅保存在本地构建目录。不要上传或发布 `target/`。GitHub Actions 跨运行复用图片、字体、缩略图和电路图缓存，不共享原始内容块。
- 生成器优先使用 `target/asset-venv` 中的 Python，否则调用系统 Python。根据首页、归档、标签页、文章标题和导航的实际用字生成 WOFF2 字体子集。符合条件的本地图片会生成 640 和 1280 像素宽的 WebP 候选，放大查看仍使用原图。衍生文件缓存位于 `target/asset-cache/`。
- 缺少 Python 依赖时本地保留原字体和图片。设置 `REQUIRE_ASSET_OPTIMIZATION=1` 可将优化失败视为构建失败，GitHub Actions 默认启用此选项。

### 4. 预览与部署

构建完成后，静态网站生成在 `rsnotablog05/public` 目录。

- **本地预览**：直接用浏览器打开 `rsnotablog05/public/index.html`。
- **部署**：将 `public` 文件夹内容推送到 GitHub Pages、Vercel 或 Netlify。

### 5. 用 Vercel 同步 GitHub Pages

GitHub Actions 生成一次站点，将 `public/` 的内容和 [Vercel 配置](deploy/vercel.json) 发布到 `syx-413/syx-413.github.io` 的 `gh-pages` 分支。GitHub Pages 和 Vercel 共用这份静态产物。

1. 在 [Vercel 新建项目](https://vercel.com/new)，通过 GitHub 导入 `syx-413/syx-413.github.io`。选择发布仓库，避免重复构建 Rust 源码。
2. 框架选 Other，根目录保留仓库根目录，输出目录设为 `.`。构建和安装命令均留空，保留原有 `.html` 链接。
3. 确认 Production Branch 为 `gh-pages`，点击 Deploy。无需为 Vercel 配置 GitHub Actions 的任何凭据。
4. 以后在源仓库运行现有 Actions 工作流。如果生成内容有变化，发布分支的新提交会触发 Vercel 部署。单独修改 Notion 内容不会触发 Git 推送。
5. 初次部署后对照两个域名的首页、标签页和一篇带中文路径的文章，检查样式、图表和搜索。

参考 [Vercel 静态站点构建配置](https://vercel.com/docs/builds/configure-a-build) 和 [Git 自动部署](https://vercel.com/docs/git)。

### 6. Notion 图片本地化

生成站点时，正文图片、封面和图标所用的 Notion S3 临时签名链接会替换为相对路径。图片按内容去重并写入 `public/assets/images/`。静态 PNG 仅在无损 WebP 更小时转换。外部图床和非图片附件仍使用原地址。

GitHub Actions 在不同构建之间复用 `target/notion-images/`。缓存只保存文件和哈希映射，不保存签名或令牌。若下载重试后仍失败，文章构建会报错，避免发布带有失效图片的新版本。

## 首页与文章归档

首页只显示站名、简短介绍和最近三篇文章。点击“全部文章”进入 `archive.html`，可按主题筛选或搜索标题与标签；导航栏的搜索入口直接打开归档页。首页与归档均由已发布文章自动生成，支持明暗主题和线条风格。

## 匿名评论

文章与 Note 使用 [Cloudflare Worker](https://blog-comments.s413.date/) 和 D1。新留言直接公开，旧邮件不会自动公开。服务地址在 [评论模板](templates/partials/comments.html) 的 form action 中。

在 Cloudflare 将 D1 数据库绑定为 `DB`，部署 [worker.mjs](deploy/comments/worker.mjs)。更换博客域名时同步更新 Worker 的 origins 并重新部署。首次加载文章时自动建表。使用本地 HTTP 预览请运行 `python -m http.server 8000 --directory public --bind 127.0.0.1`，直接打开 file:// 页面只能查看。

删除留言时在 D1 控制台执行 `SELECT id,title,name,content FROM comments ORDER BY id DESC;`，核对后执行 `DELETE FROM comments WHERE id=123;`，将 123 替换成要删除的编号。静态收录的历史评论仍在 comments.json 管理。

同一文章两次提交至少间隔 5 秒，一分钟内相同内容不能重复发布。来源检查只能限制浏览器跨站提交，不能阻止脚本灌水。访客打开页面、切回标签页或每分钟刷新一次留言列表。

## 文章中的图表与代码

### Note 中的音乐与媒体

标题为 `Note` 的页面使用自适应媒体网格，手机上自动显示为单列。直接在 Notion 中添加嵌入块即可：

- Spotify 歌曲和播客链接会转成官方播放器地址，单曲使用 152px 紧凑播放器，专辑与歌单使用 352px 播放器。
- 塞壬唱片的 `/music/歌曲编号` 链接在构建时读取官方歌曲信息，显示封面、曲名、艺人和音频控件。音频仍通过官方 CDN 播放，点击播放前不下载。接口暂不可用时保留原站收听链接。
- YouTube、B 站视频页面链接会转成播放器地址；视频文件、音频文件与 PDF 保留说明文字和原链接入口。普通网页使用较高的预览区域。

Note 隐藏播放器下方的域名与链接小字，塞壬音源加载失败时显示原站收听入口。实际播放受平台的网络、登录和嵌入限制影响。重新生成站点会刷新塞壬歌曲的音频地址。

运行 `cargo test --locked preview_note_with_official_music -- --ignored` 可生成 `target/note-preview/index.html`，预览 Note 的三首 Spotify 歌曲和《Undertopia》，无需 Notion 凭据。

### 全站浮动播放器

所有页面右下角都有音乐按钮，点击后可展开 Note 中的 Spotify 歌单或塞壬歌曲。播放器收起后继续播放，站内打开文章、标签页和子页面时保留当前播放器与进度。点击 Note 中塞壬歌曲的播放控件也会交给浮动播放器。

塞壬曲目有独立音量滑条、百分比和静音按钮；拖动到零后取消静音会恢复此前的音量。当前标签页记住音量与静音设置，切换页面和刷新后保留。Spotify 官方嵌入接口没有音量控制方法，此滑条仅作用于塞壬曲目；Spotify 可通过系统音量调节。

生成站点时会从 Note 提取歌单和官方音源，写入 `public/assets/music-config.js`。阅读内容在独立框架中导航，音乐留在外层页面，原有图表、评论和主题脚本继续正常加载。音乐需要手动开始播放。

通过 HTTP 服务预览可同时检查地址栏和前进、后退，例如运行 `python -m http.server 8000 --directory public`。直接打开本地 HTML 时也可使用播放器和站内导航，浏览器可能限制框架更新地址栏。

### 图表与代码块

在 Notion 中选择代码块语言，生成文章后即可点击图表放大查看。

| 代码块语言 | 显示方式 |
| --- | --- |
| Mermaid | 使用 Pele 渲染流程图等 Mermaid 图表 |
| JSON | 自动识别带有 `wave` 的 WaveDrom 时序图，可展开并复制源码 |
| VHDL、Verilog、SystemVerilog | 从常见的实体或模块声明提取端口，在源码上方显示接口框图 |

HDL 框图展示端口方向与总线范围，不进行电路综合。WaveDrom 支持 JSON5 写法，不执行 JavaScript 生成器。图表脚本随站点发布，部署时请保留 `public/assets/` 目录。

文章图片支持点击放大、滚轮缩放、拖动和方向键切换。按 Esc 关闭预览。

### 交互式工程图表

直接打开 [工程图表测试页](engineering-test.html)，展开示例源码并复制到 Notion 的 JSON 代码块。每个代码块放一个对象。浏览器按需加载本地 Plotly.js 或 SVG.js，无需 TeX。

| 配置 | 用法 |
| --- | --- |
| `plot: "function"` / `"waveform"` | `series` 中每条曲线提供 `expr`，或等长的 `x`、`y` 数组。用 `range` 指定自变量范围，`samples` 指定 2 到 10000 个采样点。 |
| `plot: "bode"` / `"nyquist"` | 用 `num`、`den` 表示连续时间传递函数的分子与分母，系数按 s 的幂次从高到低排列。`range` 为正角频率区间，单位 rad/s。 |
| `circuit: "buck"` / `"boost"` | `vin` 为正输入电压，`duty` 为 0.05 到 0.95 的占空比。播放开关过程或手动选择导通、关断。 |

表达式可使用 `x` 或 `t`、`pi`、四则运算、乘方 `^`、括号以及 sin、cos、tan、exp、log、log10、sqrt、abs、floor、ceil、square、triangle 等函数。乘法需要显式写出 `*`，角度使用弧度。

奈奎斯特图展示采样区间内的正负频率响应，未处理虚轴极点绕行或自动判稳。电流路径动画演示理想连续导通模式下的主回路，忽略电容纹波电流与器件损耗，不进行瞬态仿真。

### 电路图与 GitHub Actions

在 Notion 中输入 `/code` 新建代码块。语言选 Plain Text 或 LaTeX 均可，识别依据是源码的首尾标记。不要加 `$$`。粘贴完整的 `circuitikz` 或 `tikzpicture` 环境。每个代码块放一张图，不需要文档头。普通数学公式继续使用 Notion 的公式块。

```latex
\begin{circuitikz}
  \draw (0,0) to[R,l=$R$] (3,0) to[C,l=$C$] (3,-2) -- (0,-2);
\end{circuitikz}
```

可复制的示例有 [Buck](examples/buck.tex)、[MOSFET](examples/mosfet.tex) 和 [IGBT 半桥](examples/igbt.tex)。

GitHub Actions 自动安装 Node 依赖并运行示例测试，随后运行 Rust 生成器和 `npm run circuits`，最后发布 `public/`。无需系统 TeX。每张图由 node-tikzjax 通过 WebAssembly 单独编译，使用其自带的宏包和字体。建议使用英文或数学符号标注。编译失败或超过 30 秒时保留源码，详细信息见构建日志。

本地预览使用 Node.js 22 或更新版本。在仓库根目录运行以下命令即可生成 `target/circuit-preview/index.html`，无需 Notion 凭据。

```sh
npm ci --ignore-scripts
npm test
```

本地生成完整博客时，在 `cargo run --locked` 后运行 `npm run circuits`。只运行 Rust 时电路保留为源码。SVG 缓存在 `target/circuit-cache/`，按源码、编译脚本和依赖锁文件复用。

## 📂 项目结构

```
rsnotablog05/
├── src/
│   ├── main.rs        # 核心逻辑：配置读取、Notion API 抓取、页面生成
│   └── renderer.rs    # 渲染器：将 Notion Block 转换为 HTML
├── templates/         # Tera 模板文件
│   ├── index.html     # 首页
│   ├── post.html      # 文章页
│   ├── partials/      # 组件 (Header, Navbar, Footer, ArticleList)
│   └── assets/        # 静态资源 (CSS, JS, Fonts)
├── public/            # [生成目录] 最终的静态网站
└── Cargo.toml         # 依赖配置
```

## 🛠️ 自定义样式

所有样式文件位于 `templates/assets/css/`。
- **CustomSetting.css**：推荐在此文件中进行自定义修改，它会覆盖默认样式。
- **notablog.css**：核心布局样式。
- **theme.css**：颜色与字体主题。

## 📝 待办事项

- [x] 完整 Block 类型支持 (Image, Video, Audio, Pdf, Bookmark, Toggle)
- [x] 标签分类页生成
- [x] 静态资源自动拷贝
- [x] 页面图标提取 (Emoji/Image)
- [x] 本地增量抓取和资源缓存
- [ ] RSS / Atom Feed 生成
- [ ] SEO 优化 (Sitemap, Meta tags)

## 📄 许可证

MIT License
