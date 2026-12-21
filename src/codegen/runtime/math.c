#include <math.h>

double noor_math_inf(void) { return (double)INFINITY; }
double noor_math_nan(void) { return (double)NAN; }
int noor_math_is_nan(double x) { return isnan(x) ? 1 : 0; }
int noor_math_is_inf(double x) { return isinf(x) ? 1 : 0; }
int noor_math_is_finite(double x) { return isfinite(x) ? 1 : 0; }
double noor_math_abs(double x) { return fabs(x); }
double noor_math_min(double a, double b) { return fmin(a, b); }
double noor_math_max(double a, double b) { return fmax(a, b); }
double noor_math_floor(double x) { return floor(x); }
double noor_math_ceil(double x) { return ceil(x); }
double noor_math_round(double x) { return round(x); }
double noor_math_trunc(double x) { return trunc(x); }
double noor_math_fmod(double x, double y) { return fmod(x, y); }
double noor_math_sqrt(double x) { return sqrt(x); }
double noor_math_cbrt(double x) { return cbrt(x); }
double noor_math_pow(double base, double exp) { return pow(base, exp); }
double noor_math_hypot(double x, double y) { return hypot(x, y); }
double noor_math_exp(double x) { return exp(x); }
double noor_math_exp2(double x) { return exp2(x); }
double noor_math_ln(double x) { return log(x); }
double noor_math_log2(double x) { return log2(x); }
double noor_math_log10(double x) { return log10(x); }
double noor_math_sin(double x) { return sin(x); }
double noor_math_cos(double x) { return cos(x); }
double noor_math_tan(double x) { return tan(x); }
double noor_math_asin(double x) { return asin(x); }
double noor_math_acos(double x) { return acos(x); }
double noor_math_atan(double x) { return atan(x); }
double noor_math_atan2(double y, double x) { return atan2(y, x); }
double noor_math_sinh(double x) { return sinh(x); }
double noor_math_cosh(double x) { return cosh(x); }
double noor_math_tanh(double x) { return tanh(x); }
