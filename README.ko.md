<div align="center">

<img src="desktop/src-tauri/icons/128x128@2x.png" alt="Table Definer 로고" width="96">

# RDBMS Table Definer

**운영 중인 MySQL·PostgreSQL 스키마를 읽기 좋은 테이블 정의서로**

[![Latest release](https://img.shields.io/github/v/release/TeiNam/rdbms-table-definer)](https://github.com/TeiNam/rdbms-table-definer/releases/latest)
[![License](https://img.shields.io/github/license/TeiNam/rdbms-table-definer)](LICENSE)
[![Platforms: macOS, Windows, Linux](https://img.shields.io/badge/platform-macOS%20%7C%20Windows%20%7C%20Linux-lightgrey)](#quick-start)

![Rust](https://img.shields.io/badge/Rust-1.100+-000000?logo=rust&logoColor=white)
![Tauri](https://img.shields.io/badge/Tauri-2.13-24C8DB?logo=tauri&logoColor=white)
![MySQL](https://img.shields.io/badge/MySQL-5.7+-4479A1?logo=mysql&logoColor=white)
![PostgreSQL](https://img.shields.io/badge/PostgreSQL-13--18-4169E1?logo=postgresql&logoColor=white)

[![Buy Me A Coffee](https://img.shields.io/badge/Buy%20Me%20A%20Coffee-FFDD00?style=for-the-badge&logo=buy-me-a-coffee&logoColor=black)](https://buymeacoffee.com/teinam)

[다운로드](https://github.com/TeiNam/rdbms-table-definer/releases/latest) · [Quick Start](#quick-start) · [데스크톱 앱](#데스크톱-앱) · [CLI 안내](docs/cli.ko.md) · [출력 형식](docs/output-formats.ko.md)

[English](README.md) · **한국어** · [日本語](README.ja.md)

<img src="docs/assets/demo.gif" alt="td-export 를 실행해 Markdown, MySQL, localhost, shop 스키마, tmp_% 제외를 차례로 답하고 비밀번호는 보이지 않게 입력한 뒤, 만들어진 shop(localhost).md 에서 테이블별 컬럼·인덱스·외래 키를 훑어보는 과정" width="800">

</div>

RDBMS Table Definer 는 실행 중인 데이터베이스의 스키마를 읽어 테이블 정의서를 Excel, Markdown, SQL 파일로 만든다.
정의서를 제출하거나 계속 맞춰 둬야 하는데 컬럼을 스프레드시트에 손으로 옮기고 싶지 않은 사람을 위한 도구다. 터미널에서는 `td-export` 명령을, 폼이 편하면 데스크톱 앱 **Table Definer** 를 쓴다.

## 무엇이 좋은가

- **한 번 실행하면 정의서가 나온다.** 테이블과 뷰의 컬럼, 타입, 기본값, 인덱스, 외래 키, 코멘트를 스키마별 파일이나 시트로 정리한다.
- **세부 정보가 빠지지 않는다.** 파셜 인덱스의 `WHERE` 절, `DESC`·prefix 인덱스 컬럼, `varchar(255)[]` 같은 배열 타입을 그대로 남긴다.
- **실행할 수 있는 SQL 이 나온다.** 테이블, 뷰, 함수, 외래 키의 순서를 맞춰 출력하므로 다른 곳에 스키마를 다시 만들 수 있다.
- **데이터는 건드리지 않는다.** 메타데이터만 읽고 테이블의 행은 조회하지 않는다. 결과 파일은 내 컴퓨터에만 쓴다.
- **비밀번호가 드러나지 않는다.** CLI 는 화면에 표시하지 않고 입력받으며 비밀번호 플래그가 없다. 앱은 OS 키체인에 저장한다.
- **자동화하기 쉽다.** 모든 질문에 플래그와 환경 변수로 미리 답할 수 있고, `--strict` 를 주면 빠진 항목이 있을 때 실패로 끝난다.

## Quick Start

스키마를 볼 수 있는 DB 계정이 필요하다. Apple Silicon Mac 에서는 이렇게 한다.

```bash
curl -L https://github.com/TeiNam/rdbms-table-definer/releases/latest/download/td-export-macos-aarch64.tar.gz | tar xz
./td-export
```

형식, DB 종류, 주소, 사용자, 비밀번호, 스키마, 제외할 테이블을 차례로 묻는다. 기본값을 쓰려면 엔터를 누른다. `Export Complete.` 가 나오면 현재 폴더에 `shop(localhost).md` 같은 파일이 생긴다.

다른 시스템은 [최신 릴리스](https://github.com/TeiNam/rdbms-table-definer/releases/latest)에서 파일을 내려받아 압축을 풀고 똑같이 `td-export` 를 실행한다.

| 시스템 | CLI | 데스크톱 앱(베타) |
|---|---|---|
| macOS, Apple Silicon | `td-export-macos-aarch64.tar.gz` | `.dmg` |
| macOS, Intel | `td-export-macos-x86_64.tar.gz` | 없음 |
| Windows x86_64 | `td-export-windows-x86_64.zip` | `.msi` 또는 `-setup.exe` |
| Linux x86_64 | `td-export-linux-x86_64.tar.gz` | `.AppImage`, `.deb`, `.rpm` |

질문 없이 실행하려면 플래그로 넘긴다. 비밀번호는 환경 변수로 전달한다.

```bash
TD_EXPORT_PASSWORD="$DB_PASSWORD" ./td-export --db-type postgres --output excel \
  --endpoint db.example.com --user docs --database myapp \
  --target-db public --except-tables 'tmp_%,log_%' </dev/null
```

<details>
<summary>소스에서 빌드하기</summary>

Rust 1.100 이상이 필요하다.

```bash
git clone https://github.com/TeiNam/rdbms-table-definer.git
cd rdbms-table-definer
cargo build --release
./target/release/td-export
```

</details>

## 형식 고르기

| 형식 | 어울리는 곳 | 파일 |
|---|---|---|
| Excel | 문서 제출, 스프레드시트로 하는 검토 | 통합 문서 하나, 스키마마다 시트 하나 |
| Markdown | 위키와 Git. 바뀐 내용이 diff 로 보인다 | 스키마마다 `.md` 하나, 테이블 목록 포함 |
| SQL | 다른 DB 에 스키마를 다시 만들 때 | 스키마마다 `.sql` 하나, `CREATE` 문만 |

트리거, 이벤트, 집계 함수, 권한은 내보내지 않는다. 파일 이름 규칙, 실행 순서, 객체별 출력 방식은 [출력 형식](docs/output-formats.ko.md)에 있다.

## 데스크톱 앱

<img src="docs/images/desktop-ko.png" alt="Table Definer 메인 화면. prd·stg 로 묶인 접속 목록, 저장 방식과 경로, 생성 버튼이 보인다(예시 데이터)" width="800">

Table Definer 는 접속 정보를 저장해 환경별로 묶어 보여 주고, 하나든 여러 개든 전체든 클릭 한 번으로 정의서를 만든다. SSH bastion 을 거쳐 접속할 수도 있다. 화면은 한국어와 영어를 지원하고, 안에서는 같은 `td-export` 를 실행한다.

> [!IMPORTANT]
> 설치 파일에 코드 서명이 없어서 처음 열 때 시스템이 경고한다.
>
> - **macOS**: 앱을 응용 프로그램으로 옮긴 뒤 `xattr -dr com.apple.quarantine "/Applications/Table Definer.app"` 을 실행한다(업데이트할 때마다 다시).
> - **Windows**: **추가 정보 → 실행**을 누른다.
> - **Linux**: AppImage 는 먼저 파일에 `chmod +x` 를 한다.

앱은 베타다. SSH 터널, 설정, 확인한 범위와 확인하지 못한 범위는 [데스크톱 앱](docs/desktop-app.ko.md)에 적었다.

## 문서

- [CLI 안내](docs/cli.ko.md): 전체 플래그, TLS, 지원 DB, 필요한 권한
- [출력 형식](docs/output-formats.ko.md): Excel·Markdown·SQL 상세, 원본과 다른 점
- [데스크톱 앱](docs/desktop-app.ko.md): 접속 목록, SSH 터널, 설정, 설치
- [개발](docs/development.ko.md): 빌드, 테스트, 릴리스
- [Issues](https://github.com/TeiNam/rdbms-table-definer/issues): 버그 신고와 제안

CLI 의 `--help`, 경고, 오류 문구는 대부분 한국어다.

## 원작

[Sizzlei](https://github.com/sizzlei) 가 Go 로 만든 [sizzlei/TD-EXPORT](https://github.com/sizzlei/TD-EXPORT) 를 원작자의 허락을 받아 Rust 로 다시 구현하고 확장했다. [문서에 적은 수정](docs/output-formats.ko.md#출력-호환성)을 빼면 원본의 출력 형식을 유지하고, PostgreSQL 지원과 데스크톱 앱을 더했다.

## 라이선스

[MIT](LICENSE). Copyright © 2023 Sizzlei(원본), © 2026 teinam(Rust 포트).
라이선스는 상업적 이용을 허용한다. 다만 만든 사람들을 존중하는 뜻에서, 상업적으로 쓰기 전에 먼저 연락해 주기를 부탁한다.
