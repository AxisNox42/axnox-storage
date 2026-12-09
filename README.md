# AxNox Storage

고른 범위(폴더·드라이브)에서 **용량을 줄이는 방법을 전부 시도해 보고**, 실제로 줄어드는 것만,
**망가질 수 있는 것은 빼고** 적용하는 Windows 용량 관리 앱입니다.

| 방법 | 하는 일 | 되돌리기 |
|---|---|---|
| 다시 생기는 폴더 정리 | `CACHEDIR.TAG`(cargo `target` 등)·`node_modules`·`__pycache__`·7일 지난 임시 파일 삭제 | 다시 빌드·설치하면 생김 |
| 중복 파일 | 1MB 넘는 같은 파일(BLAKE3)을 하나만 남기고 휴지통으로 | 휴지통 |
| 투명 압축 (WOF) | XPRESS4K/8K/16K/LZX를 표본에 모두 시험해 고른 방식으로 압축. 파일은 평소처럼 열림 | 기록에서 압축 풀기 |
| PNG 무손실 최적화 | oxipng로 다시 압축, 3% 넘게 줄면 교체 | 원본은 휴지통 |

자동으로 빼는 것·넣지 않은 방법은 `docs/Plans/2026-12-03_axnox-storage_spec.md`에 있습니다.

## 실행·빌드

```powershell
npm install
npm run dev      # 개발 실행
npm run build    # 설치 파일 (src-tauri/target 아님: 워크스페이스 target/release/bundle/nsis)
cargo test       # 코어 테스트 (D: NTFS에 실제 파일을 만들어 WOF 압축·되돌리기까지 확인)
```

- 브라우저 미리보기: `.claude/launch.json`의 `storage-ui`(5187). `?empty=1` 빈 상태, `?result=1` 결과 화면부터.
- 실제 앱 조작: `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=9336`으로 실행 후 `.claude/storage-cdp.mjs`.
- 데이터: `%APPDATA%\AxNox Storage\settings.json`, `history.json`. Claude 셸에서 실행하면 AppData가 가상화되어 다른 곳에 써집니다(루트 `CLAUDE.md` §3.1).
- 관리자 권한 없이 돕니다. `Program Files` 안 파일은 "권한 없음"으로 건너뜁니다.
