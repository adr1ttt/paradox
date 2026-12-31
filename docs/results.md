| Bug                |   Found | Median runs | p90 runs | Max runs | Median time |   Events, shrunk | Shrink runs |
| ------------------ | ------: | ----------: | -------: | -------: | ----------: | ---------------: | ----------: |
| unsynced-vote      |   25/25 |        4385 |    13319 |    28413 |     1560 ms |          66 to 7 |         364 |
| ack-before-sync    |   25/25 |          56 |      129 |      181 |       19 ms |          70 to 6 |         279 |
| stale-log-vote     |   25/25 |           1 |        3 |        5 |        0 ms |          65 to 2 |         133 |
| commit-old-term    |   25/25 |        5547 |    16143 |    32796 |     1931 ms |         79 to 22 |         937 |
| short-quorum       |   25/25 |           4 |        7 |        8 |        1 ms |          59 to 3 |         173 |
| keep-conflict      |   25/25 |           5 |       12 |       26 |        2 ms |          70 to 3 |         219 |
| eager-truncate     |   25/25 |          56 |      200 |      268 |       22 ms |          72 to 8 |         321 |
| local-read         |   25/25 |          14 |       51 |       64 |        5 ms |          74 to 6 |         248 |
| trusted-lease      |   25/25 |       24676 |    59367 |   143095 |     8544 ms |          66 to 5 |         222 |
| double-apply       |   25/25 |           2 |        9 |       26 |        1 ms |          60 to 4 |         179 |
| forgetful-snapshot |   25/25 |         221 |      457 |      759 |       77 ms |         71 to 14 |         418 |
| blind-commit       |   25/25 |           4 |       12 |       18 |        1 ms |          59 to 2 |         137 |

Correct implementation: 0 violations in 1000000 runs, 1665 simulated hours in 95 s.
Speed on 4 threads: 10557 runs/s, 16.93 million events/s, 63286 times faster than real time.
