# 원본 편집과 파일 교환

- Mermaid와 PlantUML은 `mumu inspect input.mmd` 또는 `mumu inspect input.puml`로 편집 대상을 찾는다. `mumu edit input.mmd "ID" "새 문구" -o edited.mmd`에서 ID는 검사 결과의 실제 값으로 바꾼다. 변경 후 다시 검사하고 원문 차이를 확인한다. 직접 고칠 때도 주석, 줄바꿈과 지시문을 보존한다. 외부 include를 내려받거나 실행하지 않는다.
- `mumu to-flow input.mmd -o converted.flow`의 결과가 일반 그래프인지 원문 필드를 담은 `view`인지 확인한다. `view`만 `mumu view-source converted.flow -o restored.mmd`로 되돌릴 수 있다. 편집 전 복원본을 원문과 바이트 단위로 대조한다. 구조 변환과 시각적 일치는 별개로 확인한다.
- draw.io는 `mumu pages book.drawio`로 페이지와 경고를 확인한다. 대상 페이지가 명확할 때만 `mumu from-drawio book.drawio 1 -o first.flow`처럼 1부터 시작하는 번호를 사용한다. 재생성한 파일은 수동 좌표와 일부 도형 서식이 달라질 수 있다. `view`의 draw.io 출력은 그림 한 개로 들어갈 수 있다.
- 여러 Flow 파일은 `mumu book first.flow second.flow -o combined.drawio`로 묶고 `mumu pages combined.drawio`로 순서와 제목을 확인한다. 변경점은 `mumu diff before.flow after.flow`로 비교한다. 경고, 부분 지원, 원본만 보존한 항목을 구분한다.
