# vidu-cli

[English](README.md)

[Vidu](https://www.vidu.cn) 视频生成 API 的命令行客户端。

## Agent Skill

vidu-cli 配套了 Agent Skill，让 AI 助手（Claude Code、Cursor、Copilot 等编程工具及 OpenClaw 类 Agent）可以自动调用 vidu-cli：

```bash
# 通过 npx skills（推荐，支持 40+ agents）
npx skills add shengshu-ai/vidu-skills

# 通过 ClawHub（OpenClaw 生态）
clawhub install github:shengshu-ai/vidu-skills
```

安装后，AI 助手可以直接通过自然语言生成视频和图像，无需手动拼 CLI 参数。详见 [vidu-skills](https://github.com/shengshu-ai/vidu-skills)。

## 安装

```bash
# 通过 npm（推荐）
npm install -g vidu-cli@latest

# 通过 cargo
cargo install vidu-cli
```

## 配置

设置环境变量：

```bash
export VIDU_TOKEN=your_api_token
export VIDU_BASE_URL=https://service.vidu.cn  # 中国大陆: service.vidu.cn，海外: service.vidu.com
```

## 用法

```
vidu-cli [--format json|table] <COMMAND>

Commands:
  upload   上传图片或 MP4/MOV 视频 → 获取 ssupload URI
  task     任务操作
  element  素材（参考元素）操作
  creation 作品列表与收藏
  voice    个人克隆音色
  quota    配额、余额与积分流水
```

默认输出保持 JSON `ok` 信封。手动查看时可加全局 `--format table`；脚本可继续使用默认 JSON。

下文的 `TASK_ID`、`VOICE_ID` 和分页 token 必须替换为响应中的实际值；数字素材 ID `42`、作品 ID `123` 和标签 ID `1`、`2` 也是示例，请替换为有权限使用的真实 ID。任务 ID 与作品 ID 不能互换。

---

### 上传

上传本地图片或 MP4/MOV 视频，获取可复用的 `ssupload:?id=xxx` URI：

```bash
vidu-cli upload ./photo.jpg
vidu-cli upload ./reference.mp4
```

---

### 任务

#### 提交任务

```bash
vidu-cli task submit --type <TYPE> --model-version <VERSION> \
  [--prompt <PROMPT>] [--duration <DURATION>] [--resolution <RESOLUTION>] [OPTIONS]
```

**常用选项：**

| 选项 | 默认值 | 说明 |
|------|--------|------|
| `--duration` | MAGI-2：4；Drama、Seedance 2.6、Wan 3、HappyWan、Kling、PixVerse V7：5；其他视频模型：必填 | 视频时长（秒）。图片任务忽略此项，视频范围见各模型说明 |
| `--resolution` | Drama、Seedance 2.6、Wan 3、HappyWan、PixVerse V7：720p；MAGI-2、Kling：1080p | 输出分辨率按模型校验。较早的模型在提交时可能需要显式指定，基础报价默认 1080p |
| `--aspect-ratio` | Drama/Wan：16:9；其他省略交后端 | 图片支持正数 `w:h` 或 `auto`；`3.1` 图片限 1:10–10:1。Image 2.5 含 `3:2`、`2:3`、`21:9`、`9:21`；普通 Vidu 视频允许透传正数 `w:h`；SD2.0/Wan 含 `21:9` / `adaptive`；SD2.5 保留原有五种比例 |
| `--schedule-mode` | auto | `nopeak` 使用闲时额度，资格、剩余额度及任务/模型限制由服务端校验；`claw_pass` 使用通行证额度；`normal` 使用积分。Q4 默认 `normal`，不支持 `claw_pass`，并可按服务端规则使用 `nopeak`。SD 禁止 `nopeak`；Drama、Wan 3 和 HappyWan 只支持积分模式 `normal`。其他模型省略时自动检测有效 claw pass，否则使用 `normal` |
| `--with-audio` | 保持现有行为 | 控制支持模型的视频输出是否生成音频。`--with-audio` 开启，`--with-audio=false` 关闭；支持 `submit`、`cost`、`rerun`，与参考音频输入 `--audio` 分开使用 |
| `--audio` | - | `character2video` 的 SD（`3.2_a`）、Q4、Drama、Wan 3 或 HappyWan 参考音频。SD2.0/Q4 最多 3 段，均为 WAV/MP3；SD2.0 每段 ≤15 MiB、取整后 2–15 秒且合计 ≤15 秒；Q4 每段 ≤20 MiB、取整后 1–16 秒。Drama 最多 10 段，本地每段 ≤15 MiB、取整后每段 4–30 秒且合计 ≤30 秒。Wan 3 最多 5 段，每段 ≤15 MiB、合计 ≤15 秒，无单段最小时长限制。HappyWan 最多 10 段，每段 WAV/MP3 ≤15 MiB、时长 2–45 秒，合计 ≤45 秒 |
| `--transition` | - | `img2video` / `headtailimg2video`：`3.0` 使用 `creative` / `stable`（图生默认 `stable`，首尾帧省略时不下发），`3.1` / `3.2` 通过 `pro` / `speed` 选择版本；3.0/3.1/3.2 图生必须有转场，首尾帧可省略；`character2video 3.2` 必须有转场（`pro` / `speed` / `pro_ad` 选择其版本）（营销模式时长 3–16 秒）；`text2video 3.2` 的 `pro` / `speed` 用于选择变体，其他已知协议枚举也会原样提交。已知枚举原样透传，由后端判断试用、权限和计费；Q4 在后续阶段清空，Drama/Wan 生成端不使用 |
| `--sample-count` | 1 | 正 int32；Drama、Wan 3 和 HappyWan 为 1–4，其他套餐及动态数量限制由后端判断 |
| `--codec` | h265 | `h264`、`h265`、`h264_pro`、`h265_pro`；pro 编码的会员资格由服务端校验 |
| `--movement-amplitude` | auto | 视频运动幅度 |

Seedance 2.6 两档的图生和首尾帧、PixVerse V7 的图生可省略提示词。其他组合需要非空文本。提示词上限以 Unicode 字符数计算，服务端也会校验展开素材后的文本。

| 模型 / 任务 | 每个文本提示词上限 |
|-------------|-------------------|
| Q4（`3.4`）的 `img2video`、`character2video` | 20000 字符 |
| Wan 3（`viduq2-drama-std`）的四类视频任务 | 20000 字符 |
| HappyWan（`happywan`）的 `character2video` | 15000 字符 |
| Seedance 2.6 两档、MAGI-2 | 15000 字符 |
| Kling 4.0 | 25000 字符 |
| Kling 4.5 | 22000 字符 |
| PixVerse V7 | 20000 字符 |
| 其他已支持的生成组合，包括 SD、Q3.1 Drama 和图片任务 | 5000 字符 |

通过 `--prompt-path` / `--prompt-file` 读取的 UTF-8 提示词文件还须不超过 1 MiB，这是本地文件读取限制。普通任务最多 20 个 prompt 对象，文本、图片和素材等均占用对象数量；Drama/Wan 使用各自独立的媒体数量规则。TTS 另有下文的分段及合计长度限制。

输出编码不会因本机是否安装 `ffprobe` 而从 h265 自动改为 h264，submit/cost/rerun 保持相同编码选择。图片在任何上传前全部准备并校验，通用上传的最终字节为 512 B–10 MiB；较大的源图可以先压缩至该上限，模型格式和几何规则针对最终上传产物。素材 ID 和版本必须为正的 int64，名称仍可为空。

`--with-audio` 控制输出视频生成音频；`--audio` 仅提供参考文件，不会自动开启输出音频。查询 `task cost` 与提交 `task submit` 时请使用相同的音频选项。不传开关时保持现有行为；`task rerun` 默认保留历史音频选择，传开关可覆盖，`task rerun --with-audio=false` 也会关闭历史唇音同步设置。音频能力取决于模型，报价由后端返回。

**任务类型与约束：**

以下列出当前 CLI 支持的组合，参数限制已于 2026-11-16 按 infer 源码复核，详见[复核记录](docs/parameter-alignment-audit.zh.md#2026-11-16-文档复核)。会员、试用、闲时额度和部署配置以服务端实际校验为准。

| 类型 | 模型 | 时长 | 分辨率 | 宽高比 | 会员功能 |
|------|------|------|--------|--------|--------|
| `text2video` | 3.0, 3.1, 3.2, 3.2_a | 3.0→5s, 3.1→2-8s, 3.2→1-16s, 3.2_a→-1/4-15s | 1080p；SD2.0：480p/720p/1080p | 正数 w:h；SD 按自身枚举 | Seedance 2.0；3.1 超过 5 秒、Q3 超过 10 秒需会员 |
| `text2video`（Q3.1 Drama） | `viduq3.1-drama-std` | 4–30 秒（默认 5 秒） | 480p、720p（默认）、1080p | 16:9（默认）、9:16、1:1、4:3、3:4 | Seedance 2.5 |
| `img2video` | 3.0, 3.1, 3.2, 3.2_a | 3.0→5s, 3.1→2-8s, 3.2→1-16s, 3.2_a→-1/4-15s | 1080p；SD2.0：480p/720p/1080p | — | Seedance 2.0；3.1 超过 5 秒、Q3 超过 10 秒需会员 |
| `img2video`（Q4） | 3.4 | 3-16s | 540p, 720p, 1080p, 2k, 4k | 按输入图片确定 | 超过 10 秒及 2k/4k 需会员 |
| `headtailimg2video` | 3.0, 3.1, 3.2, 3.2_a | 3.0→5s, 3.1→2-8s, 3.2→1-16s, 3.2_a→-1/4-15s | 1080p；SD2.0：480p/720p/1080p | — | Seedance 2.0；3.1 超过 5 秒、Q3 超过 10 秒需会员 |
| `character2video` | 3.0, 3.1, 3.1_pro, 3.2, 3.2_a | 3.0→5s, 3.1→2-8s, 3.1_pro→-1/2-8s, 3.2→1-16s, 3.2_a→-1/4-15s | 1080p；SD2.0：480p/720p/1080p | 正数 w:h；SD 按自身枚举 | Seedance 2.0；3.1 / 3.1_pro 超过 5 秒、Q3 超过 10 秒需会员 |
| `character2video`（Q4） | 3.4 | 1-16s | 540p, 720p, 1080p, 2k, 4k | 正数 w:h | 超过 10 秒及 2k/4k 需会员 |
| `character2video`（Q3.1 Drama） | `viduq3.1-drama-std` | 4–30 秒（默认 5 秒） | 480p、720p（默认）、1080p | 16:9（默认）、9:16、1:1、4:3、3:4 | Seedance 2.5 |
| `text2video`、`img2video`、`headtailimg2video`、`character2video`（Wan 3） | `viduq2-drama-std` | 无视频 2–30 秒；有视频 2–30 秒且输入+输出 ≤30 秒（默认 5 秒） | 480p、720p（默认）、1080p | 16:9（默认）、9:16、1:1、4:3、3:4、21:9、adaptive | Wan 3 |
| `character2video`（HappyWan） | `happywan` | 2–45 秒（默认 5 秒） | 480p、720p（默认）、1080p | 16:9（默认）、9:16、1:1、4:3、3:4、21:9、adaptive | HappyWan |
| `text2image` | 3.1, 3.2_fast_m, 3.2_pro_m, 3.2_image_2, 3.2_image_2_5_fast, 3.2_image_2_5_pro | 0（图片） | 1080p, 2k, 4k | 正数w:h/auto；3.1限1:10–10:1 | 3.2_pro_m、3.2_image_2、Image 2.5 Fast / Pro |
| `reference2image` | 3.1, 3.2_fast_m, 3.2_pro_m, 3.2_image_2, 3.2_image_2_5_fast, 3.2_image_2_5_pro | 0（图片） | 1080p, 2k, 4k | 正数w:h/auto；3.1限1:10–10:1 | 3.2_pro_m、3.2_image_2、Image 2.5 Fast / Pro |
| `text2image`、`reference2image`（Image 2.6） | `3.2_image_2_6_fast`、`3.2_image_2_6_pro` | 0（图片） | 1080p（默认）、2k、4k；GIF 使用 1080p 设置 | 正数 w:h 或 auto；GIF 使用 1:1 | Image 2.6 Fast / Pro |

**会员功能**：Seedance 2.0（`3.2_a`）、Seedance 2.5（`viduq3.1-drama-std`，下文也称 Q3.1 Drama）、Wan 3（`viduq2-drama-std`）、`3.2_pro_m`、`3.2_image_2` 和 Image 2.5（`3.2_image_2_5_fast` / `3.2_image_2_5_pro`）需有效会员权益，可用试用以服务端判定为准。会员权益要求同样适用于 `task rerun` 使用这些模型生成新任务。积分计费说明不代表已具备模型使用权益。表中“—”表示此处未标注会员要求。

**Image 2.5 Fast / Pro 免费试用**：会员功能；有剩余试用额度时可免费试用，额度用完后需有效会员权益。试用资格及剩余额度以服务端为准。Fast / Pro 的文生图（`text2image`）、参考生图（`reference2image`）试用额度分别计算。

**图片试用参数**：`3.2_fast_m`、`3.2_pro_m`、`3.2_image_2` 和 Image 2.5 的专用试用仅适用于 `1080p`、单样本、非 `nopeak` 请求，并须匹配服务端的任务类型、模型及剩余试用次数。2k/4k 或批量请求不能沿用该试用；是否走付费流程仍由服务端判断。

**视频时长会员限制**：`3.1` / `3.1_pro` 免费账号最长 5 秒，6–8 秒需会员；Q3（`3.2`）/ Q4（`3.4`）免费账号最长 10 秒，11–16 秒需会员。此说明不适用于图片任务。

参考数量按模型分别限制。`character2video` 的 Q4 最多 **15 张直接图片**，SD2.0 最多 **9 张**；其他已支持旧模型的纯图片参考受总共 20 个 prompt 限制（一个文本时最多 **19 张**）。混用 material 时，普通旧模型的图片预算为 **7 张**，Q4/SD2.0 为15/9张，`3.1_pro` 使用后端槽位分配。一个图片 material 可能展开成多张图片，也可能是其他模态；后端负责解析及分配图片额度，CLI 不猜测未标明模态的 material；十九期模型对明确标为图片的主体按一个槽位计数。Q4 允许文本加纯音频参考；SD2.0/2.5 即使有音频，仍需图片、图片主体或视频参考。SD2.0 最多 3 段视频、3 段音频。`3.1_pro` 由后端在 48 个槽位内筛选引用：图片占 4 槽，视频每秒占 4 槽，具体时长与取整由后端计算；放不下的引用可能整条被移除。这不表示允许 48 段视频，也不表示会截短视频保留部分帧。

`reference2image` 不共用旧参考生视频的 7 张校验。只传一个文本 prompt 时，最多 **19 张直接图片**可满足后端总共 20 个 prompt 的限制。混用 material 时，后端另按 7 张额度分配直接图片和素材展开图；此时超过 7 张直接图片会被拒绝，素材展开图按剩余额度分配。CLI 的报价和提交都不在本地解析素材。

Q4 本地参考音频支持 WAV/MP3，每段 ≤20 MiB、取整后 1–16 秒，最多 3 段。

**十九期模型接入**：Seedance 2.0 使用 `3.2_a`；Seedance 2.5 使用 `viduq3.1-drama-std`；Wan 3.0 使用 `viduq2-drama-std`。会员资格由服务端校验。SD2.0 输出 4–15 秒（保留已有 `-1` 智能时长），SD2.5 输出 4–30 秒；两者支持 480p/720p/1080p。参考生使用 `character2video`，不允许仅音频参考。

SD2.0 最多 9 张图、3 段视频、3 段音频；视频/音频每段取整后 2–15 秒，每类合计 ≤15 秒。SD2.5 最多 30 张图、10 段视频、10 段音频；每段取整后 4–30 秒，每类合计 ≤30 秒。两者图片须小于 30 MiB，格式 JPEG/PNG/WebP/BMP/TIFF/GIF，边长 300–6000px，宽高比 0.4–2.5（含边界）；视频 MP4/MOV ≤200 MiB，SD2.0 视频像素总数 407,696–8,847,360；音频 WAV/MP3 ≤15 MiB。本地输入在上传前校验，已有 `ssupload` 引用由服务端读取元数据。SD2.5 默认 5 秒、720p、16:9、`normal`，转场透传；SD2.0 仍禁止 `nopeak`。


三个模型支持 `--material name:id:version` 图片/文本主体，不支持视频主体。普通图片优先占图片额度；服务端按各主体第 1 张、各主体第 2 张的顺序分配剩余额度，超出组件不加入。图片主体与普通图片合计槽位分别不得超过 9/30/10；文本主体转换成提示词描述。CLI 保留主体 ID/版本，由服务端确定模态、展开组件并校验主体图片尺寸，避免将文本主体误算为图片或使用过时组件。

Image 2.5 Fast/Pro 在五种常用比例外支持 `3:2`、`2:3`、`21:9`、`9:21`。`3.1` 生图支持 `--aspect-ratio auto`（以空比例交给后端意图分析），以及 1:10–10:1 内的正数 `w:h` 自定义比例。其他图片模型也接受可解析的正数 `w:h` 或智能空比例；普通 Vidu 视频比例允许透传，SD/Drama/Wan 仍使用各自明确的比例集合。语法校验通过不代表外部执行服务已验证支持每种自定义比例。

Wan 3 默认 5 秒、720p、16:9、`normal` 积分模式。
支持 1–4 个样本，不支持自动时长 `-1`、闲时或通行证模式；转场参数透传给后端策略判断。
`text2video` 只接受文本；`img2video` 必须有一张图片；`headtailimg2video` 必须有两张图片，
顺序为首帧、尾帧。首帧/首尾帧模式不能混入视频或音频参考。
`character2video` 至少提供一个参考，最多 10 张图、5 段视频、5 段音频，总计 20 个媒体，保留纯音频参考支持。
原始图片支持 JPEG/PNG/BMP/WEBP（PNG 不含透明通道）、模型上限 20 MiB，边长 240–8000px，宽高比 1:8–8:1，且仍须满足通用上传限制。
本地可解析视频最大 100 MiB，边长 240–4096px；不套用图片的宽高比限制。
视频每段 1–15 秒；音频无单段最小时长限制；视频、音频每类总时长最多 15 秒；输入视频总时长加输出时长最多 30 秒；有无视频输入，输出均为 2–30 秒。例如输入视频总时长为 15 秒时，输出可选 2–15 秒；输入总时长为 2 秒时，输出可选 2–28 秒。
本地音频支持 WAV/MP3，最大 15 MiB。已有 `ssupload` 素材由服务端校验；混合输入时也由服务端校验完整时长集合。
报价由后端返回。

```bash
# Wan 3 文生视频：2 秒、480p
vidu-cli task submit --type text2video --prompt "一只猫在雨中行走" \
  --model-version viduq2-drama-std --duration 2 --resolution 480p --wait

# Wan 3 生成有声视频
vidu-cli task submit --type text2video --prompt "海浪拍打沙滩的声音" \
  --model-version viduq2-drama-std --duration 3 --with-audio --wait

# Wan 3 多模态参考：本地文件会自动上传
vidu-cli task submit --type character2video --prompt "参考人物、镜头和配乐生成视频" \
  --model-version viduq2-drama-std --image ./character.jpg \
  --video ./reference.mp4 --audio ./soundtrack.wav --with-audio

# 使用与生成相同的默认参数报价，不创建任务或上传素材
vidu-cli task cost --type text2video --model-version viduq2-drama-std
```

**HappyWan 参考生视频**

HappyWan 需要有效会员权益，使用 `normal` 积分模式，每次可生成 1–4 个样本，输出自带音频。提交时需要一条文本提示词和至少一个图片、视频或音频参考，最多可用 50 张图、10 段视频及 10 段音频。文本与主体等提示项合计最多 71 项。已上传的素材和主体展开后的图片由服务端校验。

- 图片支持 JPEG、PNG、BMP、WebP、TIFF、GIF，上传压缩前最大 30 MiB，边长 240–8000 像素。
- 视频支持 MP4/MOV，单段最大 200 MiB，边长 240–4096 像素。图片和视频的宽高比均须在 1:8–8:1 内。
- 音频支持 WAV/MP3，单段最大 15 MiB。视频和音频单段均为 2–45 秒，每种类型各自合计最多 45 秒，输出时长单独限制为 2–45 秒。

报价使用服务端当前价格。有参考视频时，通过 `--reference-video-duration-ms` 传入所有参考视频的总毫秒数。只使用图片或音频时可省略该参数。

```bash
# 参考视频 5 秒，输出 10 秒
vidu-cli task cost --type character2video --model-version happywan \
  --duration 10 --reference-video-duration-ms 5000

vidu-cli task submit --type character2video --model-version happywan \
  --prompt "用图 1 的角色延续视频 1 的镜头" \
  --image ./character.jpg --video ./reference.mp4 --duration 10 --wait
```

**Seedance 2.6、MAGI-2、Kling 和 PixVerse V7**

六个模型均需有效会员权益，使用 `normal` 积分调度。Seedance 2.6 两档支持每次 1–4 个成片，其他四个模型每次生成一个。Seedance 2.6 两档和 PixVerse V7 固定生成音频。Kling 4.5 提供无声的 480p 样片和 1080p 成片。

| 模型 ID | 任务类型 | 时长（默认） | 分辨率（默认加粗） |
| --- | --- | --- | --- |
| `viduq4.1-drama-std` | 文生、图生、首尾帧、参考生 | 4–30 秒（5 秒） | **720p**、1080p、4k |
| `viduq4.1-drama-fast` | 文生、图生、首尾帧、参考生 | 4–30 秒（5 秒） | **720p**、1080p |
| `magi-2` | 参考生 | 4–30 秒（4 秒） | **1080p** |
| `kling-4.0` | 文生、图生、首尾帧、参考生 | 3–30 秒（5 秒） | 720p、**1080p**、4k |
| `kling-4.5` | 文生、图生、首尾帧 | 3–45 秒（5 秒） | 480p、**1080p** |
| `pixverse-v7` | 文生、单首帧图生、参考生 | 3–60 秒（5 秒） | 480p、**720p**、1080p、2k |

文生、图生、首尾帧和参考生分别对应 `text2video`、`img2video`、`headtailimg2video` 和 `character2video`。

- **Seedance 2.6** 图生及首尾帧沿用首图比例。文生和参考生支持 16:9、9:16、1:1、4:3、3:4，默认 16:9。参考生至少需要一张图、图像主体或一段视频。标准版最多 30 张图、10 段视频、10 段音频，Flash 分别为 10、5、5。视频和音频各自单段 4–30 秒，每类合计最多 30 秒。
- **MAGI-2** 参考生接受最多 10 张图或图像主体以及 5 段视频。参考视频单段 2–30 秒，合计最多 30 秒。积分按输出时长报价。
- **Kling 4.0** 图生、首尾帧和参考生均可附带最多 5 段参考视频，单段 3–30 秒，合计最多 30 秒。参考生可使用最多 10 张图或图像主体。
- **PixVerse V7** 图生默认 `adaptive`，文生和参考生默认 16:9。参考生接受最多 30 张图或主体、5 段视频、10 段音频，支持音频作为唯一参考媒体。单段视频或音频 3–30 秒，按类型合计最多 30 秒。音频可上传 WAV、MP3 或 M4A。

Seedance 2.6 两档和 PixVerse V7 的参考生，以及 Kling 4.0 的图生、首尾帧和参考生，可以在报价时重复传入 `--video`。先上传一次，把返回的 `ssupload_uri` 同时用于报价和提交。Kling 4.0 报价使用上传时记录的时长，提交时由服务端重新探测。

```bash
vidu-cli upload ./reference.mp4
# 将 123 换成上一步返回的实际上传 ID
vidu-cli task cost --type character2video --model-version viduq4.1-drama-std \
  --duration 10 --video 'ssupload:?id=123'
vidu-cli task submit --type character2video --model-version viduq4.1-drama-std \
  --duration 10 --video 'ssupload:?id=123' --prompt "延续这个镜头" --wait
```

**Image 2.6 输出格式**

Image 2.6 Fast 和 Pro 的 `task submit`、`task cost` 和 `task rerun` 都支持 `--output-format png|svg|gif`，默认 PNG。SVG 每次生成一张。GIF 可用 `--gif-preset` 选择 `640x640_16`（16 帧）或 `896x896_9`（9 帧，默认值）。GIF 始终使用方形设置，预设指定目标尺寸和帧数。重跑默认保留历史格式和预设。

Image 2.6 需要有效会员权益或符合条件的试用，由服务端判断。支持普通积分及服务端允许的通行证额度。闲时模式不可用。
有可用试用次数时，可在 `task submit` 或 `task rerun` 中加 `--use-trial`。试用使用 1080p 设置、单样本和普通调度。`task cost` 返回付费报价。

```bash
vidu-cli task cost --type text2image --model-version 3.2_image_2_6_fast \
  --output-format gif --gif-preset 640x640_16

vidu-cli task submit --type reference2image --model-version 3.2_image_2_6_pro \
  --image ./sketch.png --prompt "把这张草图转成简洁的矢量插画" \
  --output-format svg --wait --output ./artwork.svg
```

**示例：**

```bash
# 文生视频
vidu-cli task submit \
  --type text2video \
  --prompt "一只猫在雨中漫步" \
  --model-version 3.2 \
  --duration 8 \
  --resolution 1080p \
  --aspect-ratio 16:9

# Q3.1 Drama（时长、分辨率和宽高比使用模型默认值）
vidu-cli task submit --type text2video --prompt "黎明时安静的街道" \
  --model-version viduq3.1-drama-std

# 图生视频（本地文件或 URL）
vidu-cli task submit \
  --type img2video \
  --prompt "画面缓缓动起来" \
  --model-version 3.1 \
  --duration 4 \
  --resolution 1080p \
  --transition pro \
  --image ./scene.jpg

# 首尾帧生视频
vidu-cli task submit \
  --type headtailimg2video \
  --prompt "平滑过渡" \
  --model-version 3.2 \
  --duration 5 \
  --resolution 1080p \
  --transition pro \
  --image ./start.jpg \
  --image ./end.jpg

# 参考素材生视频
vidu-cli task submit \
  --type character2video \
  --prompt "角色向前走" \
  --model-version 3.2 \
  --duration 4 \
  --resolution 1080p \
  --transition pro \
  --image ./character.jpg \
  --material "mychar:42:1"
```

#### 查询任务结果

```bash
vidu-cli task get <TASK_ID> [--details] [--output <DIR>]
```

返回 `task_id`、`state`、`type`、`model`；失败任务还包含 `err_code`、`err_msg`。

使用 `--output` / `-o` 在任务完成时下载媒体文件到本地目录：

```bash
vidu-cli task get "$TASK_ID" --output ./results
```

如果任务状态不是 `success`，下载会跳过，响应中包含 `download_skipped: "task not ready"`。

#### 历史、详情与等待

```bash
vidu-cli task list --state success --pagesz 20
vidu-cli task get "$TASK_ID" --details
vidu-cli task wait "$TASK_ID" --timeout 1800 --poll-interval 5 --output ./results
vidu-cli --format table task list
```

`task list` 的 `--state`、`--type`、`--scene` 可重复；用 `--page-token` 继续游标翻页。`get --details` 增加原始 `input`、`settings` 与包含实际 `creation_id` 的 `creations`。

`submit`、`tts`、`lip-sync`、`compose`、`extend`、`upscale`、`upscale-image`、`rerun` 都支持 `--wait [--timeout 1800] [--output DIR]`。提交命令上的 `--timeout`、`--output` 需要同时使用 `--wait`。例如：

```bash
vidu-cli task submit --type text2video --prompt "黎明时安静的街道" \
  --model-version viduq3.1-drama-std --wait --output ./results
```

等待进度写入 stderr，最终结果写入 stdout。超时或中断只结束本地等待，不取消服务端任务；失败或超时返回非零状态。`task get` 仍只查询一次。

#### 管理任务与复用作品

```bash
vidu-cli task cancel "$TASK_ID"
vidu-cli task delete "$TASK_ID"
vidu-cli task rerun "$TASK_ID" --prompt "改成雨天" --wait
vidu-cli task extend --creation-id 123 --duration 4 --transition extendspeed --wait
vidu-cli task upscale-image --creation-id 123 --resolution 2k --wait
```

取消只适用于进入 `processing` 前的任务，且不支持 `clip_compose`；删除是历史记录软删除，`queueing`、`processing` 状态不允许删除。具体权限由服务端校验。

`rerun` 从历史输入创建新的付费任务，支持原有六类图片/视频 submit 任务；可覆盖 prompt（含 `--prompt-path` / `--prompt-file`）、模型（`--model-version` / `--model`）、时长和分辨率，保留参考素材，不保证相同 seed 复现。延长要求已完成、可访问的 1080p 视频作品，固定模型 3.1、1080p，延长 1–7 秒，默认 `extendspeed`；也可选 `extendpro`，套餐和总时长仍由服务端校验。图片增强以已有图片作品为输入，默认 2k，可选 720p、1080p、2k、4k。

仅当 `--model-version` 实际改变时，rerun 沿用已有的版本设置迁移行为：保留兼容选择；需要替换时，3.0 图生/首尾帧使用 `stable`，需要 `pro` / `speed` 的 3.1/3.2 使用 `speed`，生成端不消费转场的目标移除转场。这是 CLI 的跨模型迁移默认值，不表示后端禁止该字段；未切换模型时保留历史转场原值，由后端执行试用、权限和计费判断。历史 `codec: unspecified` 在 rerun 时按后端默认编码处理。不兼容的计费模式回到目标模型默认值（Q4/Drama 为 `normal`）；历史 vendor model 交由服务端重新选择。原 style 保留，切到 3.0 且 style 为空或缺失时使用 `general`。时长和分辨率继续沿用历史值，需要时请显式覆盖以符合新模型约束。

#### 视频超分与积分预估

`task upscale` 接受已有视频作品或单个视频素材；`--creation-id` 和 `--video` 必须二选一。`--resolution` 必填，支持 `720p`、`1080p`、`2k`、`4k`，源作品无需是 1080p。

```bash
# 已有作品：自动读取时长，等待完成并下载
vidu-cli task upscale --creation-id 123 --resolution 2k --wait --output ./results

# 本地视频：自动读取时长并上传，默认返回 task_id
vidu-cli task upscale --video ./input.mp4 --resolution 4k

# 远程素材：必须填写完整源视频的时长（正整数秒，不负责裁剪）
vidu-cli task upscale --video 'https://example.com/input.mp4' --duration 8 --resolution 2k
vidu-cli task upscale --video 'ssupload:?id=123' --duration 8 --resolution 1080p

# 预估与提交使用相同输入、分辨率和时长规则
vidu-cli task upscale-cost --creation-id 123 --resolution 2k
vidu-cli task upscale-cost --video ./input.mp4 --resolution 4k
vidu-cli task upscale-cost --video 'ssupload:?id=123' --duration 8 --resolution 2k
```

本地文件支持 MP4/MOV/AVI，大小不超过 500 MiB，必须包含视频轨且非空。优先使用内置 MP4 解析器读取时长，无法解析时使用本机 `ffprobe`；两者都无法读取时会报错。自动读取的时长四舍五入为整数秒，必须处于 `1..2147483647` 范围，作品和本地输入不允许通过 `--duration` 覆盖。URL/ssupload 不做远程时长探测，调用者负责提供准确的完整源视频时长，且须在上述整数范围内。

`upscale-cost` 只查询报价，不上传本地文件、不创建任务，也不接受 `--wait`、`--timeout`、`--output`。输出沿用 `cost_credits`、`current_credits`、`can_submit` 和 `original_cost_credits`；价格由服务端返回，`can_submit` 仅表示报价时的余额判断，不保证素材一定通过任务校验。

超分使用普通积分模式，供应商由服务端选择。提交失败不会自动重提；`--wait` 默认等待 1800 秒，超时不会取消后台任务，可使用返回的任务 ID 继续执行 `vidu-cli task wait "$TASK_ID" --timeout 1800 --output ./results`。图片超分仍使用原有 `upscale-image` 命令。

#### 口型同步

用文本或音频驱动视频口型：

```bash
# 文本模式
vidu-cli task lip-sync --video ./clip.mp4 --text "你好，世界！" --voice-id English_Aussie_Bloke

# 音频模式
vidu-cli task lip-sync --video ./clip.mp4 --audio ./speech.mp3
```

支持视频格式：MP4/MOV/AVI ≤500MB。支持音频格式：MP3/WAV/AAC/M4A ≤100MB。

#### 列出口型同步可用声音

```bash
vidu-cli task lip-sync-voices
```

#### 文字转语音（TTS）

```bash
# 基本用法（单段）
vidu-cli task tts --prompt "你好，这是一个测试。" --voice-id "Chinese (Mandarin)_Reliable_Executive"

# 多段模式，每段可指定情绪
vidu-cli task tts \
  --text "大家好！" \
  --text "这是一个令人兴奋的消息。" \
  --voice-id "Chinese (Mandarin)_Reliable_Executive" \
  --emotion happy \
  --emotion surprised \
  --subtitle-enable=false \
  --speed 1.2 \
  --volume 80 \
  --language-boost "Chinese"
```

`--prompt`（单段）和 `--text`（可重复，多段）互斥。使用 `--text` 时，每个 `--emotion` 按顺序与对应的 `--text` 段配对。

CLI 最多接受 20 段，每段非空且不超过 2000 个字符。infer 会将各段去除首尾空白后拼接，要求合计不超过 2500 个汉字（Unicode Han）且总字符数不超过 5000；拆段不会绕过合计限制。`--subtitle-enable` 默认开启，后端只允许单段生成字幕，因此多段请求必须显式传 `--subtitle-enable=false`。情绪仅支持 `happy`、`sad`、`angry`、`fearful`、`disgusted`、`surprised`、`calm`、`neutral`；当前 CLI 仅检查情绪长度，枚举和合计字符数由后端校验。

**参数：**

| 参数 | 必填 | 默认值 | 范围 | 说明 |
|------|------|--------|------|------|
| `--prompt` | 是* | - | 1-2000 字符 | 单段文本（*与 `--text` 互斥） |
| `--text` | 是* | - | 1–20 段，每段 1–2000 字符 | 多段文本（*与 `--prompt` 互斥）；另受上述合计长度限制 |
| `--voice-id` | 是 | - | 见声音列表 | 语音合成声音 ID |
| `--speed` | 否 | 1.0 | 0.5-2.0 | 语速倍率 |
| `--volume` | 否 | 80 | 0-100 | 音量 |
| `--emotion` | 否 | - | 上述英文枚举，可重复 | 按顺序与 `--text` 配对，数量不能多于文本段数 |
| `--subtitle-enable` | 否 | true | true / false | 生成字幕 JSON；仅支持单段，多段须传 false；别名 `--subtitle-enabled` |
| `--language-boost` | 否 | - | Chinese, English, auto 等 | 增强特定语言/方言识别 |
| `--schedule-mode` | 否 | auto | claw_pass, nopeak, normal | 计费/排队模式：`nopeak` 使用闲时额度并由服务端校验资格、剩余额度和任务/模型限制；`claw_pass` 使用通行证额度；`normal` 使用积分。省略时若有有效 claw pass 则自动选择，否则使用 `normal` |

#### 列出 TTS 可用声音

```bash
vidu-cli task tts-voices
```

---

### 预估消耗

提交任务前查询积分消耗：

```bash
# 视频/图片任务
vidu-cli task cost --type text2video --model-version 3.2 --duration 8

# Q3.1 Drama 默认 duration 5、720p、16:9
vidu-cli task cost --type text2video --model-version viduq3.1-drama-std

# TTS 任务（按字符数计费）
vidu-cli task tts-cost --text "你好，这是一个测试。" --voice-id "Chinese (Mandarin)_Reliable_Executive" --pitch 0

# 口型同步任务
vidu-cli task lip-sync-cost --duration 5 --voice-id English_Aussie_Bloke
```

---

### 配额

```bash
# 查询 claw-pass 每日配额
vidu-cli quota pass

# 查询用户积分余额
vidu-cli quota credit

# 积分流水（数字页，从 0 开始）
vidu-cli quota records --page 0 --pagesz 20
```

---

### 素材

管理个人、官方和社区主体。以下命令对所有用户可用，不需要配置环境开关。

`element create` 创建第二代图片主体。通过 `--tag` 指定 `element tags` 返回的数字分类 ID。可以传本地图片、HTTP 图片地址或已有平台资产 ID。图片和资产 ID 不能混用，第一张为主图。普通主体省略描述时由服务端生成。

创建主体或用 `element update` 替换素材时，**普通主体传 1–3 张图片，商品主体传 1–20 张图片**。同时修改分类时，按目标分类的上限传图。

```bash
vidu-cli element tags
vidu-cli element create --name "商品" --tag "$TAG_ID" --image ./product.png
vidu-cli element create --name "商品" --tag "$TAG_ID" --asset-id "$ASSET_ID"
# 创建和图片替换也支持 --asset_id 别名。
vidu-cli element update "$ELEMENT_ID" --asset_id "$ASSET_ID"
vidu-cli element update "$ELEMENT_ID" --tag "$TAG_ID"
```

**商品主体**

把 `$PRODUCT_TAG_ID` 设为商品分类的数字 ID。创建时照常传 `--name` 和图片。`--brief` 接收 JSON 对象或文件路径，内容直接放进 `extension.brief`。

```bash
vidu-cli element create --tag "$PRODUCT_TAG_ID" --name "旅行背包" --image ./front.jpg --video ./demo.mp4 --brief ./product.json
vidu-cli element update "$ELEMENT_ID" --asset-id "$IMAGE_ASSET_ID" --video ./new.mp4
vidu-cli element update "$ELEMENT_ID" --image ./new.jpg
vidu-cli element update "$ELEMENT_ID" --image ./new.jpg --video ./front.mp4 --video ./side.mp4
vidu-cli element update "$ELEMENT_ID" --brief ./updated-product.json
```

`--video` 仅用于商品，支持本地文件、HTTP(S) 地址或已上传的素材 URI（`ssupload:?id=...`）。上传支持 MP4、MOV 和 WebM，每个文件最多 50 MiB。多个视频重复传 `--video`。视频不占图片名额。

**传入素材会整体替换原有图片和视频。** 请一次传入全部需要的素材。只传图片会移除原视频，传视频时必须同时用 `--image` 或 `--asset-id` 指定图片。不传素材参数时，原素材不变。

**传入 `--brief` 会整体替换 `extension.brief`。** 请传入要保留的全部字段。只传价格会移除原品牌、卖点等其他资料。省略 `--brief` 保留原资料，传 `--brief '{}'` 清空资料。改名用 `--name`，服务端会忽略 Brief 内的 `product_name`。Brief 中的图片和视频信息不会触发上传或替换素材。

代际是可选查询条件：`--edition 1` 筛选第一代，`--edition 2` 筛选第二代。通常无需指定；不传则不按代际筛选。可以与该来源支持的关键词、分类和分页条件组合。

| 命令和来源 | 代际筛选 |
| --- | --- |
| 个人 `list` / `search --source personal` | 支持 `--edition 1/2` |
| 官方 `list` / `search --source official` | 支持 `--edition 1/2` |
| 官方 `favorites --source official` | 支持 `--edition 1/2` |
| 社区 `search` / `favorites --source community` | 不支持 |

`list` 默认查询个人，`search` 和 `favorites` 默认查询社区。社区搜索和社区收藏列表不支持 `--edition`。个人和官方搜索允许仅用代际作为搜索条件。

```bash
# 通常无需指定代际
vidu-cli element list --keyword "商品"

# 需要时再按代际筛选
vidu-cli element list --source official --edition 2 --keyword "商品"
vidu-cli element search --source personal --edition 1 --keyword "角色"
vidu-cli element search --source official --edition 2
vidu-cli element favorites --source official --edition 2
```

个人、官方和社区查询列表均返回 `description`，截取前 100 个字符；无描述时返回空字符串。完整描述通过 `get` 获取。

响应中的 `edition` 表示主体代际：`1` 为第一代，`2` 为第二代；表格显示“第一代／第二代”。通常无需按代际筛选。

详情、更新、删除、收藏和取消收藏直接使用主体 ID，无需指定代际。第一代支持 `--label` / `--clear-labels` 编辑个人标签；第二代不支持个人标签；创建和第二代更新可通过单个 `--tag` 指定平台预设分类。两代编辑时名称是否合法均由服务端校验。第一代更新支持名称、描述和个人标签，编辑描述时保留原风格，暂不支持换图。`--image` 和 `--asset-id` 图片更新仅支持第二代图片主体；非图片主体不能换图。`update --tag` 整体替换原分类，可在同一次更新中替换素材。分类不能与 `--label` / `--clear-labels` 混用。名称、描述及整体替换图片需要具备主体编辑权限。`--recaption` 修改描述；仅修改名称或描述不会重新上传图片。

### 作品

```bash
vidu-cli creation list --page 0 --pagesz 20
vidu-cli creation list --favorites-only --page 0 --pagesz 20
vidu-cli creation favorite 123
vidu-cli creation unfavorite 123
```

列表使用数字页（offset）并返回 `total`；收藏列表包含当前用户有权访问的收藏作品，不限于本人作品。使用 `task get --details` 或作品列表返回的作品 ID。

### 个人克隆音色

```bash
vidu-cli voice create --audio ./voice-sample.wav --name "我的旁白" --wait --timeout 1800
vidu-cli voice list --pagesz 20
vidu-cli voice get "$VOICE_ID"
vidu-cli voice update "$VOICE_ID" --name "新旁白" --description "适合故事讲述"
vidu-cli voice wait "$VOICE_ID" --timeout 1800
vidu-cli task tts --prompt "你好" --voice-id "$VOICE_ID" --wait
```

`VOICE_ID` 须设为 create/list 返回的个人 `voice_...` ID。录音为本地文件，须为 10–300 秒、不超过 20 MiB。上传完成接口同步审核，通过后才使用 `ssupload` URI 发起复刻。默认付费；`--use-trial` 显式申请试用，失败不会自动改为付费重提。

不加 `--wait` 时，create 在上传审核后提交复刻并返回 ID；加上后继续等待复刻。`--timeout` 需要 `--wait`，只控制复刻等待，默认 1800 秒。`voice wait` 通过 SSE 等待，无轮询间隔参数；超时或中断不取消服务端复刻。列表使用 `--page-token` 游标。create 不接受 description，创建后用 update 修改。没有音色删除命令；原有 `task tts-voices`、`task lip-sync-voices` 继续列官方静态音色。

## 许可证

MIT
