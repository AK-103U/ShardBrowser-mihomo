# 引擎锁定

上游把引擎放在固定文件名下（`ShardX-Windows.zip` 等），每次更新都会覆盖旧文件，CDN 上永远只剩最新版。如果跟着上游的清单走，上游一更新，所有安装都会在下次启动时自动换成新引擎，旧引擎也会被删掉。

这个 fork 把引擎锁定在自己备份的版本上。

## 怎么工作

启动器读的是这个仓库 `main` 分支上的 `runtime.json`（`src-tauri/src/runtime.rs` 的 `MANIFEST_URL`），里面和锁定有关的字段：

| 字段 | 作用 |
| --- | --- |
| `archives` | 每个压缩包的 ETag（上游 R2 的值），用来判断装的是不是这一版 |
| `archive_base` | fork 备份所在的 Release 下载目录 |
| `archive_sha256` | 每个压缩包必须对上的 SHA-256 |

下载一个已锁定的压缩包时：

1. **先从 fork 的备份下载**（`archive_base`）。
2. fork 备份下载失败时，**最后才试上游 CDN**，并且只有上游提供的还是同一个文件（ETag 相同）时才会用。上游已经换了版本的话直接拒绝。
3. 不管从哪里下载，SHA-256 对不上就拒绝，原有引擎不动。

读不到 `runtime.json`（离线，或 raw.githubusercontent.com 访问不了）时，按编译进程序的那份 `runtime.json` 锁定。

## 换成新的锁定版本

上游发布新引擎、你测试满意后再做：

1. 下载上游 CDN 上的全部压缩包和上游当前的 `runtime.json`，按 8 MiB 分片算出 R2 的 ETag，和上游清单逐个比对，再生成 `SHA256SUMS.txt`。
2. 在本仓库新建一个 Release，tag 用 `engine-<Chromium 版本>-build<N>`，**标成预发布，不设为最新版**（否则会挡住启动器自动更新用的 `releases/latest`）。上传上面的文件，并核对大小。
3. 把上游新的 `runtime.json` 内容合进本仓库的 `runtime.json`，保留 `mihomo_version`，把 `archive_base` 换成新 Release 的下载目录，`archive_sha256` 换成新的值。
4. 先确认新 Release 的文件都能下载，再推送到 `main`。推送后，已安装的启动器下次启动就会换成新引擎。
5. 编译进程序的那份清单要等下一次发布启动器才会更新。

合并上游代码时，上游对 `runtime.json` 的改动会和这里的字段冲突。这是有意的：冲突会提醒你，引擎版本要按上面的步骤来换，不能直接接受上游的版本。

## 许可

引擎是上游的闭源程序，不在本仓库的 MIT 许可范围内。上游禁止逆向、分发修改过的引擎、用于商业反检测产品。备份 Release 里只放上游原版、未经修改的文件。
