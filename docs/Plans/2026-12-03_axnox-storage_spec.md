# AxNox Storage — 용량 관리 (spec, 2026-12-03)

## 목표
고른 범위(폴더·드라이브) 안에서 **줄일 수 있는 방법을 전부 시도해 보고**, 실제로 줄어드는 것만,
그리고 **망가질 수 있는 것은 빼고** 적용한다. 적용한 것은 기록에 남기고 되돌릴 수 있게 한다.

## 범위 지정
- 범위: 폴더/드라이브 여러 개, 각각 켜고 끄기. 드라이브 빠른 추가.
- 제외 폴더 목록(결과 화면의 "이 폴더 제외"로도 추가).
- 필터: N일 넘게 안 바뀐 파일만(기본 14일), 방법별 켜고 끄기.

## 방법 (시도 → 적용)
| 방법 | 시도 | 적용 | 되돌리기 |
|---|---|---|---|
| 다시 생기는 폴더 정리 | `CACHEDIR.TAG`(cargo `target` 등), `package.json` 옆 `node_modules`, `__pycache__`, TEMP 안 7일 지난 파일 | 지움(확인 모달) | 다시 빌드/설치하면 생김 |
| 중복 파일 | 크기 → 앞 64KB 해시 → BLAKE3 전체 해시 | 하나만 남기고 휴지통 | 휴지통 |
| 투명 압축(WOF) | 종류(실행 파일·텍스트·데이터)별 표본을 같은 드라이브에 복사해 XPRESS4K/8K/16K/LZX **4가지 모두** 압축해 봄 → 가장 좋은 것(LZX가 3%p 안쪽으로만 낫다면 빠른 XPRESS) | 파일마다 압축, 2% 못 줄면 되돌림 | 앱에서 압축 풀기 |
| PNG 무손실 최적화 | 표본을 oxipng로 압축해 봄 | 3% 이상 줄면 바꾸고 원본은 휴지통 | 휴지통 |

## 자동 제외 (망가질 수 있는 것)
- Windows·복구·`WindowsApps`·`ProgramData\Microsoft`·휴지통·`System Volume Information`, 페이지/최대 절전 파일, 시스템+숨김 파일
- 바로가기·정션·OneDrive 온라인 전용 파일(읽으면 받아짐), 암호화(EFS), 이미 압축됨, sparse
- 투명 압축: 자주 쓰는 파일(DB·로그·가상 디스크·`.sys` 드라이버), 이미 압축된 형식(사진·영상·zip…), 8KB 미만, NTFS가 아닌 드라이브, 최근에 바뀐 파일
- 중복·PNG: 프로그램 폴더(`.dll`이 있는 폴더 아래, Program Files·AppData·steamapps·`.`폴더·node_modules)
- 정리: 24시간 안에 바뀐 빌드 폴더(빌드 중일 수 있음)
- 적용 때 사용 중·권한 없음 → 건너뜀

## 시도했지만 넣지 않은 방법 (화면에 이유 표시)
JPEG→JPEG XL(못 여는 프로그램 많음), 영상·음악 재인코딩(손실·되돌릴 수 없음), 하드링크 중복 묶기(한쪽 고치면 둘 다 바뀜),
NTFS LZNT1(덜 줄고 조각남), zip·docx 내부 재압축(형식 깨질 위험), Windows 폴더 압축(업데이트·부팅 위험).

## IPC
`get_state`(설정·드라이브·결과·기록) · `save_settings` · `pick_folder` · `start_scan`/`cancel` → 이벤트 `scan-progress`·`scan-done`·`scan-error`
· `exclude_path` · `apply(method)` → `apply-progress`·`apply-done` · `undo(op_id)`

## 디자인
v2 토큰(Switch `base.css` 복사), 앱 색 `#e3c84a`(아이콘·진행 바만). 사이드바: 범위 · 결과 · 기록.
데이터: `%APPDATA%\AxNox Storage\settings.json`, `history.json`.
