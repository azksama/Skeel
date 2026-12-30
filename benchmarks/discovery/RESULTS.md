# Discovery results

The [method and limits](README.md) apply to all tables. Durations are milliseconds. Each warm cell shows median / p95.

The 10,000-skill control was repeated after the initial build overlapped timing. The original exact median was 12,037.76 ms. All control columns for this size use the repeat.

## Stdio latency with metrics enabled

| Skills | Engine | First request | Restart | Exact | Ranked | Read | Two clients |
|---:|---|---:|---:|---:|---:|---:|---:|
| 100 | 0.3.1 | 163.20 | 94.55 | 80.28 / 82.44 | 80.72 / 84.59 | 22.34 / 23.26 | 93.15 / 96.96 |
| 100 | Indexed | 69.01 | 23.05 | 8.28 / 8.99 | 8.43 / 9.01 | 7.00 / 8.26 | 9.95 / 14.26 |
| 1,000 | 0.3.1 | 3,866.03 | 785.40 | 767.66 / 793.80 | 760.72 / 776.63 | 180.73 / 185.62 | 829.35 / 841.57 |
| 1,000 | Indexed | 711.08 | 60.40 | 8.25 / 9.13 | 8.42 / 9.11 | 7.09 / 8.30 | 10.98 / 15.98 |
| 10,000 | 0.3.1 | 40,807.68 | 8,085.40 | 8,193.20 / 8,804.01 | 8,346.69 / 10,504.65 | 1,948.33 / 2,280.60 | 13,097.25 / 14,113.32 |
| 10,000 | Indexed | 7,350.70 | 459.52 | 12.13 / 12.81 | 11.54 / 12.41 | 8.79 / 9.34 | 14.44 / 20.96 |

## Update visibility and resource use

Edit, delete and restore measure the first correct response after the file operation. CPU is process time per warm exact call, RSS is the largest sample for that series and disk is the closed index. Read operations include all process I/O. Baselines count equivalent full loads for two interleaved discoveries.

| Skills | Engine | Edit | Delete | Restore | CPU ms | RSS MiB | Disk MiB | Read ops | Baselines |
|---:|---|---:|---:|---:|---:|---:|---:|---:|---:|
| 100 | 0.3.1 | 86.35 | 81.38 | 84.03 | 78.12 | 10.52 | 0.00 | 605.0 | 4 |
| 100 | Indexed | 9.68 | 7.26 | 6.83 | 2.34 | 13.43 | 0.23 | 5.0 | 2 |
| 1,000 | 0.3.1 | 770.61 | 761.40 | 772.53 | 766.41 | 11.10 | 0.00 | 6,005.0 | 4 |
| 1,000 | Indexed | 7.04 | 7.75 | 6.82 | 3.12 | 15.60 | 1.48 | 5.0 | 2 |
| 10,000 | 0.3.1 | 10,771.05 | 11,093.31 | 8,141.39 | 8260.16 | 15.34 | 0.00 | 60,004.9 | 4 |
| 10,000 | Indexed | 14.25 | 9.21 | 8.09 | 4.69 | 19.00 | 13.56 | 5.1 | 2 |

## Validation · 19 positive, 5 negative, 22 relevant documents

| Mode | Top 1 | Recall | Miss | Empty on negatives | Direct | Wrong direct |
|---|---:|---:|---:|---:|---:|---:|
| 0.3.1 | 47.4% | 68.2% | 36.8% | 60.0% | 2 | 0 |
| Indexed | 100.0% | 100.0% | 0.0% | 100.0% | 2 | 0 |
| Auto | 100.0% | 100.0% | 0.0% | 100.0% | 5 | 0 |
| Budget 100 | 100.0% | 100.0% | 0.0% | 100.0% | 2 | 0 |

One copy of every main document is 5,812 o200k_base tokens. Repeating that for all 24 tasks would supply 139,488 document tokens. Each actual selected file counts once per task, including direct answers.

| Mode | Search input | Lists | Read input | Files | Total |
|---|---:|---:|---:|---:|---:|
| 0.3.1 | 348 | 1,400 | 163 | 866 | 2,777 |
| Indexed | 348 | 1,147 | 250 | 1,231 | 2,976 |
| Auto | 444 | 1,009 | 214 | 1,231 | 2,898 |
| Budget 100 | 444 | 776 | 250 | 1,231 | 2,701 |

## Test · 24 positive, 6 negative, 28 relevant documents

| Mode | Top 1 | Recall | Miss | Empty on negatives | Direct | Wrong direct |
|---|---:|---:|---:|---:|---:|---:|
| 0.3.1 | 50.0% | 67.9% | 37.5% | 50.0% | 3 | 0 |
| Indexed | 100.0% | 100.0% | 0.0% | 100.0% | 3 | 0 |
| Auto | 100.0% | 100.0% | 0.0% | 100.0% | 5 | 0 |
| Budget 100 | 100.0% | 100.0% | 0.0% | 100.0% | 3 | 0 |

One copy of every main document is 5,812 o200k_base tokens. Repeating that for all 30 tasks would supply 174,360 document tokens. Each actual selected file counts once per task, including direct answers.

| Mode | Search input | Lists | Read input | Files | Total |
|---|---:|---:|---:|---:|---:|
| 0.3.1 | 469 | 1,771 | 203 | 1,119 | 3,562 |
| Indexed | 469 | 1,034 | 314 | 1,623 | 3,440 |
| Auto | 589 | 947 | 288 | 1,623 | 3,447 |
| Budget 100 | 589 | 769 | 314 | 1,623 | 3,295 |

## Live codex-cli 0.180.0 · gpt-6.3-astra

Provider counters for complete turns. Cached input is a subset of input. The rows below do not add the skill payloads from the previous tables.

| Mode | Correct | Input | Cached input | Input excluding cached | Output |
|---|---:|---:|---:|---:|---:|
| Full | 4/4 | 94,560 | 22,272 | 72,288 | 42 |
| Native | 4/4 | 161,724 | 119,111 | 42,613 | 390 |
| Skeel | 4/4 | 242,905 | 206,739 | 36,166 | 495 |
| Skeel replay | 4/4 | 216,823 | 184,046 | 32,777 | 447 |

The replay is a separate observation. Cache state, tool choices and turn length vary. These figures do not establish an end-to-end percentage saving.

## Codex tool calls

Provider input includes cached input. The MCP column counts tokens in returned text with o200k_base and is already represented in input. An outer Codex exec can group several inner calls. [Protocol and limitations](README.md#codex-call-and-idle-controls).

| Environment | Method | Correct | Exact file sets | exec | MCP text | Input | Cached | Uncached | Output |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|
| Isolated | Native | 4/4 | 4/4 | 3 | 0 | 96,444 | 70,786 | 25,658 | 251 |
| Isolated | Skeel before | 4/4 | 4/4 | 11 | 675 | 181,073 | 157,878 | 23,195 | 529 |
| Isolated | Skeel direct | 4/4 | 4/4 | 7 | 510 | 130,628 | 112,229 | 18,399 | 357 |
| Default | Native | 4/4 | 4/4 | 3 | 0 | 112,621 | 76,784 | 35,837 | 243 |
| Default | Skeel before | 4/4 | 4/4 | 11 | 658 | 242,797 | 199,266 | 43,531 | 494 |
| Default | Skeel long hint | 4/4 | 4/4 | 7 | 658 | 170,070 | 138,182 | 31,888 | 391 |
| Default | Skeel direct | 4/4 | 4/4 | 7 | 459 | 176,059 | 141,166 | 34,893 | 339 |

### Ordinary tasks with no retrieval instruction

Each row compares the same working directory and task across four fresh turns. Delta is direct minus before. Clean omits Skeel and the test skills. Native includes 100 local skills.

| Environment | Task | Clean input | Native input | Skeel before | Skeel direct | Delta | Correct | No tool calls |
|---|---|---:|---:|---:|---:|---:|---:|---:|
| Isolated | arithmetic | 11,607 | 13,621 | 11,631 | 11,631 | +0 | 4/4 | 4/4 |
| Isolated | uppercase | 11,612 | 13,628 | 11,636 | 11,636 | +0 | 4/4 | 4/4 |
| Default | arithmetic | 15,773 | 17,788 | 15,777 | 15,781 | +4 | 4/4 | 4/4 |
| Default | uppercase | 15,780 | 17,798 | 15,784 | 15,788 | +4 | 4/4 | 4/4 |
