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
- **💬 评论系统**：内置 Utterances 评论支持。
- **📱 响应式设计**：完美适配移动端和桌面端阅读。

## 🚀 快速开始

### 1. 准备工作

确保你已经安装了 [Rust](https://www.rust-lang.org/tools/install) (Cargo)。

### 2. 配置 Notion

1.  Duplicate [这个 Notion 模板](https://www.notion.so/b6fcf809ca5047b89f423948dce013a0) 到你的工作区。
2.  创建一个 Notion Integration，并获取 `Internal Integration Token`。
3.  在 Notion 中将该数据库 Share 给你的 Integration。
4.  用环境变量 `NOTION_TOKEN` 和 `DATABASE_ID` 指定 Integration 令牌和数据库 ID。GitHub Actions 使用同名仓库 Secrets。请勿将令牌提交到仓库。

### 3. 运行生成

在项目根目录下运行：

```bash
cd rsnotablog05
cargo run
```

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

## 文章中的图表与代码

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
- [ ] 增量构建 (缓存机制)
- [ ] RSS / Atom Feed 生成
- [ ] SEO 优化 (Sitemap, Meta tags)

## 📄 许可证

MIT License
