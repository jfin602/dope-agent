# Mentor 10 follow-up — isolated switch and resource measurements

Date: 2026-12-28. Result: **PASS for the measured disposable-profile switch path; PARTIAL for product latency and resource acceptance.** This run used the existing source release binary from the [packaged speech probe](10-native-speech-probe-2026-12-28.md), SHA-256 `7e901e4ce88a29bbcd6e0c8a04b6632168e409046520e59cb78c05914c5b6a58`. It predates the button-tooltip UI edit; project routing code was unchanged by that edit.

The daemon ran as a foreground child with a fresh private `HOME`, `XDG_RUNTIME_DIR`, General persistence explicitly off, managed voice off and the exact configured model name. Two empty fixture source roots and private project stores were created under `/dev/shm/mentor-switch.623srz__`. A pseudo-terminal supplied the exact `yes` creation confirmation and one-use `y` selection approvals. The first harness attempt exposed group-write permissions inherited from its temporary parent; the registry correctly rejected it as `Unsafe agent home parent`. The successful run set every relevant private directory to 0700. No owner database, socket, service or source folder was opened or changed.

After `ping` and project creation, the daemon was idle for five seconds. `/proc/<daemon-pid>/stat` showed **0.000 seconds additional daemon CPU**, and `/proc/<daemon-pid>/status` showed **13,400 KiB RSS and peak RSS**. Ten A→B→General cycles then made 30 separately approved CLI/IPC transitions. Each response identified the expected brain and read grant; final status was General with folder read off and an epoch 30 higher than the initial status.

| CLI/IPC transition | Count | Minimum | Median | P95 sample | Maximum |
| --- | ---: | ---: | ---: | ---: | ---: |
| Select A | 10 | 120.2 ms | 124.7 ms | 125.6 ms | 136.3 ms |
| Select B | 10 | 92.7 ms | 100.8 ms | 105.3 ms | 115.2 ms |
| Return to General | 10 | 64.5 ms | 75.5 ms | 75.9 ms | 82.3 ms |

The 30 transitions took **3.020 seconds wall time**. The daemon used **0.510 seconds CPU** in that interval, or **16.9% of one core**; final RSS and peak RSS were **14,468 KiB**. Times include fresh CLI process launch, the scripted approval response and IPC; they are not native button-to-visible-header timings. P95 is the ninth value in each sorted ten-sample set, so the small sample limits its precision. No answer, model, speech worker, background observation or UI process was active; these numbers cannot establish answer latency or full-product idle/active cost.

The disposable daemon exited 0 and its profile and source roots were removed. The owner's service stayed separate. Native UI switch timing, model-connected answers, physical voice and installed service resource acceptance remain **OPEN**. Overall Mentor Mode acceptance remains **PARTIAL**.
