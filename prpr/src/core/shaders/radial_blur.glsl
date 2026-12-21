#version 100
// Adapted from https://godotshaders.com/shader/radical-blur-shader/
precision mediump float;

varying lowp vec2 uv;
uniform sampler2D screenTexture;

uniform float centerX; // %0.5% 0..1
uniform float centerY; // %0.5% 0..1
uniform float power; // %0.01% 0..1
uniform float sampleCount; // %6% int 1..64

void main() {
  vec2 step_uv = -power * (uv - vec2(centerX, centerY));
  vec2 cur_uv = uv;
  vec3 c = vec3(0.0);
  for (float i = 0.0; i < 64.0; ++i) {
    if (i >= sampleCount) break;
    c += texture2D(screenTexture, cur_uv).rgb;
    cur_uv += step_uv;
  }
  gl_FragColor.rgb = c / sampleCount;
}
