MACRO (
  description "A ratio of two polynomials in Horner form, for x near one half; NULL for NULL x",
  arguments (x FLOAT),
  returns FLOAT,
);

CASE
  WHEN (@x) IS NULL
  THEN NULL
  ELSE (
    SELECT
      CASE
        WHEN ABS(q) <= 0.5
        THEN q
        * (
          (
            (
              (
                (
                  (
                    (
                      1111.1111111111111111 * r + 22222.222222222222222
                    )
                    * r + 33333.333333333333333
                  )
                  * r + 44444.444444444444444
                )
                * r + 5555.5555555555555555
              )
              * r + 666.66666666666666666
            )
            * r + 77.777777777777777777
          )
          * r + 8.8888888888888888888
        )
        / (
          (
            (
              (
                (
                  (
                    (
                      9999.999999999999999 * r + 11111.111111111111111
                    )
                    * r + 22222.22222222222222
                  )
                  * r + 3333.3333333333333333
                )
                * r + 444.44444444444444444
              )
              * r + 55.555555555555555555
            )
            * r + 6.6666666666666666666
          )
          * r + 1
        )
        ELSE 0
      END
    FROM (
      SELECT
        @x - 0.5 AS q,
        0.25 - (@x - 0.5) * (@x - 0.5) AS r
    )
  )
END
