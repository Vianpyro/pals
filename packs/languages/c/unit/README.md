# C unit-test runner (ADR-0045)

`unity.c`, `unity.h`, `unity_internals.h` and `LICENSE.txt` are Unity v2.6.1, unmodified, from <https://github.com/ThrowTheSwitch/Unity/tree/v2.6.1> (MIT):

```
b90e735a54cf3b3765ab6caa955d11a1488ee73d9c6152cdc98576c2d17cb871  unity.c
9db174d3c2c6424fd35c0980c5941d124c5ebb0f48e8172f997a2aa9554b64ea  unity.h
fcd8b3f6b412ac0ab599547eb8a30b6d7f3f0af77aab31f7a1822a2a8fc9a2b2  unity_internals.h
907d9e859c6433703c0c183de3ddeaaf4baf3d517382f8f368b2c190fd2581d1  LICENSE.txt
```

`pals.h` and `main.c` are the runner: the judge generates each test file's table of tests, and `main.c` runs the tests it names (`apps/judge/src/suite.rs`).
