# Security policy

kitbash is Copyright (C) 2026 by Eugene Flanagin. Licensed under the MIT License.

## Reporting a problem

Please report security problems privately, by email to **eflanagin@pm.me**, with "kitbash security" in the subject.
Don't open a public issue for them. Include:

- the kitbash version (`kitbash --version`);
- what you did, what happened, and what you expected;
- a proof of concept if you have one.

You will get an answer within a week. A fix ships in a new release, and the CHANGELOG credits you unless you prefer
otherwise.

## Scope

In scope: kitbash's own code in this repository (the `kitbash` command line, the `kitbash-gui` window and
`kitbash-core`). For example:

- files written outside the folders kitbash is meant to touch;
- path traversal through pack archives or pack names;
- downloads that skip their size or SHA-256 check;
- a way to make the window run something it shouldn't.

Out of scope: the third-party programs kitbash works with (OptiScaler, DLSSNR-AMD, OtterRR (formerly OpenRR-ASI),
OpenRR, GOverlay, Wine/Proton, Mesa). Report those to their own projects. Mods that you import and run in your games are also out of scope: kitbash
places them, but it can't vouch for what they do.

## Supported versions

Only the newest release gets fixes.
