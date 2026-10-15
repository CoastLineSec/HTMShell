# CPU pixel fixtures

The basic-shell PNG files are required tracked test inputs. Tests must not read
ignored example output as their reference. These images retain the verified
basic-shell baseline bytes; moving them here does not change the expected
rendering.

The separate color-filters reference remains tracked with that example. Its
PNG uses straight RGBA alpha, while internal frame pixels use premultiplied
alpha. Golden updates must explain their semantic pixel changes and pass the
independent alpha and renderer regressions before acceptance.
