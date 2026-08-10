
因仅找到window上的tcping，苦于linux没有，遂尝试，使用智谱5.2，采用rust语言，完整、可编译、可验证的 tcping 实现，功能与 Eli Fulkerson(https://www.elifulkerson.com/projects/tcping.php) 版 tcping（v0.39）保持一致。已对照原始 C++ 源码逐行核对输出格式、统计块、jitter 公式与退出码。

# 多架构平台支持
| 架构 | 平台 | 文件名 |
|---|---|---|
|x86_64/amd64/c86 架构|linux-x64|tcping-linux-x64|
|x86_64/amd64/c86 架构|windows-x64|tcping-windows-x64.exe|
|x86_64/amd64/c86 架构|macos-x64|#tcping-macos-x64(github action 构建超时暂无法生成)|
|arrch64/arm64  架构|linux-arm64|tcping-linux-arm64|
|arrch64/arm64  架构|windows-arm64|tcping-windows-arm64.exe|
|arrch64/arm64  架构|macos-arm64|tcping-macos-arm64|


# 实现要点

     TCP 握手计时：TcpStream::connect_timeout 是阻塞调用，其耗时即 SYN→SYN/ACK→ACK 在内核侧的往返时间，与原版 QueryPerformanceCounter 包裹 connect() 的语义一致；计时在调用前启动、返回后立即停止，不计最后一段 ACK 的在线缆上的传输时间。
     
     DNS 解析与 4/6 偏好：用 (host, port).to_socket_addrs() 取地址列表，按 -4/-6 过滤；-r 周期触发重新解析。
     
     HTTP 模式：手动构造原始 HTTP/1.1 请求报文（Connection: close、User-Agent: tcping.exe (www.elifulkerson.com)），读取全部响应后解析状态码与字节数，kbit/s = bytes_received * 8 / http_response_time_ms，与原版公式 bytes*1000/rcv_time * 8/1000 等价。
     
     Jitter：无 depth 时 current = rt - (sum_prev / (n-1))；有 depth 时用滚动缓冲区取最近 depth 个值求均值；统计时对 abs(current) 求 min/max/avg。
     
     Ctrl-C：ctrlc crate 设置原子标志，首次按打印 Control-C，循环检测到即优雅退出并打印统计；第二次强制 exit(1)（对齐原版 Wow, you really mean it...）。
     
     -js：clap 短选项为单字符，无法直接定义多字符 -js；通过 argv 预处理把 -js / -js5 改写为 --js，再以长选项接收 depth。

# 项目结构
```bash
tcping-rs/
├── Cargo.toml
└── src/
    ├── main.rs
    ├── cli.rs
    ├── probe.rs
    ├── http.rs
    └── output.rs
```

# 一、完整选项表
## 1. 协议与地址族

| 选项 | 含义 | 示例 |
|---|---|---|
| `-4` | 优先使用 IPv4 | `tcping -4 www.example.com 443` |
| `-6` | 优先使用 IPv6 | `tcping -6 ipv6.google.com 443` |


  
## 2. 探测次数与间隔

| 选项 | 含义（含默认值） | 示例 |
|---|---|---|
| `-t` | 持续 ping，直到按 Ctrl+C 停止 | `tcping -t www.example.com 443` |
| `-n count` | 发送 `count` 次后停止，默认 4 | `tcping -n 10 www.example.com 443` |
| `-i interval` | 两次探测间隔 `interval` 秒，默认 1，可填小数 | `tcping -i 0.5 -n 20 www.example.com 443` |
| `-w interval` | 等待响应超时 `interval` 秒，默认 2，可填小数 | `tcping -w 5 www.example.com 443` |


  
## 3. 输出与格式

| 选项 | 含义 | 示例 |
|---|---|---|
| `-d` | 每行输出加上日期时间 | `tcping -d -t www.example.com 443` |
| `-c` | 仅在状态变化时才输出（适合长时间监控） | `tcping -c -t www.example.com 443` |
| `--header` | 输出含命令行参数与时间戳的头部；使用 `--tee` 时自动启用 | `tcping --header www.example.com 443` |


  
## 4. 行为与控制

| 选项 | 含义 | 示例 |
|---|---|---|
| `-f` | 建立连接后强制再发送至少 1 字节数据 | `tcping -f www.example.com 80` |
| `-g count` | 连续 `count` 次失败后放弃 | `tcping -g 3 www.example.com 443` |
| `-s` | 首次成功后立即退出（脚本中常用于快速判断端口是否通） | `tcping -s www.example.com 443` |
| `-r count` | 每 `count` 次探测重新做一次 DNS 解析，防止 IP 变更未感知 | `tcping -r 5 -t www.example.com 443` |


  
## 5. 抖动（Jitter）统计

| 选项 | 含义 | 示例 |
|---|---|---|
| `-j` | 计算抖动，定义为本轮响应时间与历史平均值的差值 | `tcping -j -n 20 www.example.com 443` |
| `-js depth` | 同 `-j`，但使用最近 `depth` 次结果计算滚动平均值 | `tcping -js 10 -n 50 www.example.com 443` |


  
## 6. 声音提示（-b）

| 取值 | 行为 | 示例 |
|---|---|---|
| `-b 1` | "on down"：原先是通，现在不通时蜂鸣 | `tcping -b 1 -t www.example.com 443` |
| `-b 2` | "on up"：原先不通，现在恢复时蜂鸣 | `tcping -b 2 -t www.example.com 443` |
| `-b 3` | "on change"：状态变化时蜂鸣 | `tcping -b 3 -t www.example.com 443` |
| `-b 4` | "always"：每次探测都蜂鸣 | `tcping -b 4 -n 5 www.example.com 443` |


  
## 7. 日志与文件

| 选项 | 含义 | 示例 |
|---|---|---|
| `--tee filename` | 将输出同时写入 `filename`（覆盖） | `tcping --tee result.log -t www.example.com 443` |
| `--append` | 与 `--tee` 配合，改为追加而非覆盖 | `tcping --tee result.log --append -t www.example.com 443` |
| `--file` | 把"destination"参数当作文件名，逐行读取目标地址进行探测；此模式下不保留统计 | `tcping --file targets.txt` |


  
## 8. HTTP 模式专属

进入 HTTP 模式后，tcping 会发起 GET/HEAD/POST 请求并返回文档大小、HTTP 状态码与近似带宽 kbit/s。注意：URL 不要带 http:// 前缀，也不要用 :port 写在 URL 里，端口作为单独参数传入。
| 选项 | 含义 | 示例 |
|---|---|---|
| `-h` | 启用 HTTP 模式 | `tcping -h www.elifulkerson.com/index.html 80` |
| `--get` | 等价于 `-h`，显式启用 HTTP 模式 | `tcping --get www.elifulkerson.com/index.html 80` |
| `--head` | 用 HEAD 代替 GET | `tcping --head www.elifulkerson.com/index.html 80` |
| `--post` | 用 POST 代替 GET | `tcping --post www.example.com/api 8080` |
| `-u` | 在 HTTP 模式下，每行输出都附带目标 URL | `tcping -h -u www.elifulkerson.com/index.html 80` |
| `--proxy-server proxyserver` | 通过 `proxyserver` 发起请求 | `tcping -h www.example.com/index.html 80 --proxy-server proxy.local` |
| `--proxy-port port` | 指定代理端口，默认 3128 | `tcping -h www.example.com/index.html 80 --proxy-server proxy.local --proxy-port 8080` |
| `--proxy-credentials user:pass` | 发送 `Proxy-Authorization: Basic` 头 | `tcping -h www.example.com/index.html 80 --proxy-server proxy.local --proxy-credentials alice:secret` |

  

HTTP 模式输出示例：
```bash
Probing 64.22.103.201:80/tcp - HTTP is open - time=31.288ms rcv_time=31.951 status=200 bytes=4052 kbit/s=~1014.554
```
 
 

## 9. 目标与端口位置参数

| 参数 | 说明 | 示例 |
|---|---|---|
| `destination` | DNS 名称、IP 地址；HTTP 模式下可为路径形式 URL | `tcping www.example.com 443` |
| `port` | TCP 端口 1–65535，未指定时默认 80 | `tcping www.example.com 22` |



     

> 在 HTTP 模式下，正确写法是 tcping www.elifulkerson.com/index.html 8080，而 tcping http://www.elifulkerson.com:8080/index.html 会失败。

## 10. 其他

| 选项 | 含义 | 示例 |
|---|---|---|
| `-v` | 打印版本号并退出 | `tcping -v` |


  
# 二、返回值

| 退出码 | 含义 | 典型用途 |
|---|---|---|
| `0` | 所有探测均成功 | 脚本中视为"端口健康" |
| `1` | 没有任何一次探测成功 | 脚本中视为"端口不可达" |
| `2` | 部分成功、部分失败 | 脚本中视为"不稳定" |



可在 shell 中结合判断：
```bash
tcping -s www.example.com 443 && echo "OK" || echo "DOWN"
```
 
# 三、典型场景示例

场景 1：长时间监控某服务端口并记录到文件
```bash
tcping -t -d -i 2 -r 10 --tee port-monitor.log --append www.example.com 443
```
 

每 2 秒探测一次，每行带时间戳，每 10 次重新解析 DNS，结果追加写入 port-monitor.log。

场景 2：只关心状态变化（端口从通变不通或反之）
```bash
tcping -t -c -b 3 -g 5 www.example.com 443
```
 

只在状态翻转时打印输出并蜂鸣，连续 5 次失败后放弃。

场景 3：快速判断端口是否开放（脚本友好）
```bash
tcping -s -w 2 www.example.com 443
```
 

成功一次立即返回退出码 0，便于在 CI/CD 或部署脚本中等待端口就绪。

场景 4：批量探测多个目标

先准备 targets.txt，每行一个 host port：
```text
  
www.example.com 443
db.internal 5432
cache.internal 6379
```
 

然后执行：
```bash
 
tcping --file targets.txt
```
 

注意 --file 模式下不输出统计信息。

场景 5：通过代理测试 HTTP 接口
```bash

tcping -h -u --head www.example.com/api/health 80 \
  --proxy-server proxy.local --proxy-port 8080 \
  --proxy-credentials alice:secret
``` 
 

通过本地代理用 HEAD 方法请求健康检查接口，每行输出附带 URL。

场景 6：测量延迟抖动
```bash
 
tcping -j -js 10 -i 0.2 -n 100 www.example.com 443
```
 

以 200ms 间隔连续探测 100 次，用最近 10 次的滚动平均计算抖动，适合评估链路稳定性。
# 四、与 ICMP ping 的关键差异与注意事项

>     tcping 测的是 TCP 握手往返时间，不是 ICMP 往返；目标端口关闭、被防火墙 RESET 或 DROP 时表现不同——RST 通常立即返回失败，DROP 则等到 -w 超时。     测得的延迟略低于真实 RTT，因为最后一个 ACK 的传输时间被排除，仅计入其离开发送端网卡的时间。     在 HTTP 模式下，time 为握手耗时，rcv_time 为接收完整响应耗时，kbit/s 仅为近似值。     -f 强制发送 1 字节可触发某些应用层设备的响应，但对方可能因收到非预期数据而主动关闭连接。     --file 模式下部分选项不生效且不保留统计信息，适合做连通性巡检而非延迟测量。


# 五、安装

> Windows：从官网下载 tcping.exe（0.39 版，PE32 可执行文件），放入 C:\Windows\System32 或任意 PATH 目录即可；也可下载源码包自行编译。     Linux/macOS：Eli Fulkerson 版主要为 Windows 二进制；类 Unix 平台可考虑同名的 Go 版 tcping（pouriyajamshidi/tcping，支持 winget、brew、go install 等），但选项集与本说明文档不完全一致。     查看版本：tcping -v。

参数组合顺序建议：tcping [模式/行为选项] [计数/间隔] [输出/日志] destination port，例如 `tcping -t -i 1 -d --tee out.log www.example.com 443`，可读性较好。
# 安装指南
# 方式一：下载预编译版本（推荐）

前往 https://github.com/angyuang/tcping/releases 页面，下载与你的操作系统和架构相匹配的可执行文件即可开箱即用。
方式二：源码编译

# 如果你已安装 Rust 工具链，可直接在本地编译：

```Bash

git clone https://github.com/angyuang/tcping.git
cd tcping-rust
cargo build --release
```

编译产物将生成在 target/${{ matrix.target }}/release/${{ matrix.asset_name }} 目录下
```bash
# 移动并重命名所有文件（所有平台）
# x86_64 架构
mv artifacts/tcping-linux-x64/tcping artifacts_renamed/tcping-linux-x64
mv artifacts/tcping-windows-x64.exe/tcping.exe artifacts_renamed/tcping-windows-x64.exe
#mv artifacts/tcping-macos-x64/tcping artifacts_renamed/tcping-macos-x64

# ARM64 架构
mv artifacts/tcping-linux-arm64/tcping artifacts_renamed/tcping-linux-arm64
mv artifacts/tcping-windows-arm64.exe/tcping.exe artifacts_renamed/tcping-windows-arm64.exe
mv artifacts/tcping-macos-arm64/tcping artifacts_renamed/tcping-macos-arm64

          # ============================================
          # x86_64 架构
          # ============================================

          # Linux x86_64
          - os: ubuntu-latest
            target: x86_64-unknown-linux-gnu
            asset_name: tcping
            display_name: tcping-linux-x64

          # Windows x86_64
          - os: windows-latest
            target: x86_64-pc-windows-msvc
            asset_name: tcping.exe
            display_name: tcping-windows-x64.exe

          ## macOS x86_64 (Intel) timeout build failed
          #- os: macos-13
          #  target: x86_64-apple-darwin
          #  asset_name: tcping
          #  display_name: tcping-macos-x64

          # ============================================
          # ARM64 架构
          # ============================================

          # Linux ARM64 (原生 ARM 运行器)
          - os: ubuntu-24.04-arm
            target: aarch64-unknown-linux-gnu
            asset_name: tcping
            display_name: tcping-linux-arm64

          # Windows ARM64 (预览版)
          - os: windows-11-arm
            target: aarch64-pc-windows-msvc
            asset_name: tcping.exe
            display_name: tcping-windows-arm64.exe

          # macOS ARM64 (Apple Silicon)
          - os: macos-latest
            target: aarch64-apple-darwin
            asset_name: tcping
            display_name: tcping-macos-arm64
            
```
