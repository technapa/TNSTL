import React, { useEffect, useRef, useState, useCallback } from 'react';

export interface Viewer3DProps {
  itemId: string;
  version: number;
  theme: 'light' | 'dark';
  compact?: boolean;
  onCapturePoster?: (pngBytes: number[]) => Promise<void> | void;
}

interface MeshHeader {
  renderedTris: number;
  trueTris: number;
  hasColors: boolean;
  dimX: number;
  dimY: number;
  dimZ: number;
  radius: number;
}

interface MaterialPreset {
  id: string;
  label: string;
  rgb: [number, number, number];
}

const MATERIAL_PRESETS: MaterialPreset[] = [
  { id: 'steel', label: 'Acier CAO', rgb: [0.337, 0.510, 0.714] },
  { id: 'technapa', label: 'Orange TechNapa', rgb: [0.918, 0.404, 0.047] },
  { id: 'titanium', label: 'Titane', rgb: [0.455, 0.506, 0.569] },
  { id: 'charcoal', label: 'Anthracite', rgb: [0.225, 0.258, 0.305] },
  { id: 'ivory', label: 'Ivoire', rgb: [0.855, 0.835, 0.788] },
];

const MESH_VS = `#version 300 es
precision highp float;

layout(location = 0) in vec3 a_pos;
layout(location = 1) in vec3 a_normal;
layout(location = 2) in vec3 a_color;

uniform mat4 u_mvp;

out vec3 v_pos;
out vec3 v_normal;
out vec3 v_color;
out vec3 v_bary;

void main() {
  v_pos = a_pos;
  v_normal = a_normal;
  v_color = a_color;
  int vid = gl_VertexID % 3;
  if (vid == 0) v_bary = vec3(1.0, 0.0, 0.0);
  else if (vid == 1) v_bary = vec3(0.0, 1.0, 0.0);
  else v_bary = vec3(0.0, 0.0, 1.0);
  gl_Position = u_mvp * vec4(a_pos, 1.0);
}
`;

const MESH_FS = `#version 300 es
precision highp float;

in vec3 v_pos;
in vec3 v_normal;
in vec3 v_color;
in vec3 v_bary;

uniform vec3 u_eye;
uniform vec3 u_baseColor;
uniform int u_useNativeColor;
uniform int u_wireMode; // 0 = solid, 1 = solid + edges, 2 = pure wireframe

out vec4 outColor;

void main() {
  vec3 V = normalize(u_eye - v_pos);
  vec3 N = normalize(v_normal);
  if (dot(N, V) < 0.0) {
    N = -N;
  }

  vec3 up = vec3(0.0, 0.0, 1.0);
  vec3 camRight = normalize(cross(up, V));
  if (length(camRight) < 0.001) {
    camRight = vec3(1.0, 0.0, 0.0);
  }
  vec3 camUp = normalize(cross(V, camRight));

  vec3 keyDir = normalize(V * 0.45 - camRight * 0.55 + camUp * 0.72);
  vec3 fillDir = normalize(V * 0.50 + camRight * 0.70 - camUp * 0.20);
  vec3 H = normalize(keyDir + V);

  float ndotlKey = max(dot(N, keyDir), 0.0);
  float ndotlFill = max(dot(N, fillDir), 0.0);
  float hemi = 0.5 + 0.5 * N.z;
  float spec = pow(max(dot(N, H), 0.0), 28.0) * 0.22;
  float rim = pow(1.0 - abs(dot(N, V)), 3.0) * 0.12;

  vec3 albedo = (u_useNativeColor == 1) ? v_color : u_baseColor;
  float lighting = 0.27 + 0.14 * hemi + 0.53 * ndotlKey + 0.20 * ndotlFill;
  vec3 lit = albedo * lighting + vec3(spec + rim);

  if (u_wireMode > 0) {
    vec3 d = fwidth(v_bary);
    vec3 a3 = smoothstep(vec3(0.0), d * 1.35, v_bary);
    float edgeFactor = 1.0 - min(min(a3.x, a3.y), a3.z);
    if (u_wireMode == 2) {
      if (edgeFactor < 0.15) discard;
      outColor = vec4(mix(albedo * 0.5, vec3(0.08, 0.12, 0.18), 0.45), 1.0);
      return;
    }
    lit = mix(lit, lit * 0.32, edgeFactor * 0.72);
  }

  outColor = vec4(clamp(lit, 0.0, 1.0), 1.0);
}
`;

const GRID_VS = `#version 300 es
precision highp float;
layout(location = 0) in vec3 a_pos;
layout(location = 1) in vec4 a_col;
uniform mat4 u_mvp;
out vec4 v_col;
void main() {
  v_col = a_col;
  gl_Position = u_mvp * vec4(a_pos, 1.0);
}
`;

const GRID_FS = `#version 300 es
precision highp float;
in vec4 v_col;
out vec4 outColor;
void main() {
  outColor = v_col;
}
`;

function compileShader(gl: WebGL2RenderingContext, type: number, src: string): WebGLShader {
  const sh = gl.createShader(type)!;
  gl.shaderSource(sh, src);
  gl.compileShader(sh);
  if (!gl.getShaderParameter(sh, gl.COMPILE_STATUS)) {
    const info = gl.getShaderInfoLog(sh) || 'Shader compile error';
    gl.deleteShader(sh);
    throw new Error(info);
  }
  return sh;
}

function createProgram(gl: WebGL2RenderingContext, vsSrc: string, fsSrc: string): WebGLProgram {
  const vs = compileShader(gl, gl.VERTEX_SHADER, vsSrc);
  const fs = compileShader(gl, gl.FRAGMENT_SHADER, fsSrc);
  const prog = gl.createProgram()!;
  gl.attachShader(prog, vs);
  gl.attachShader(prog, fs);
  gl.linkProgram(prog);
  gl.deleteShader(vs);
  gl.deleteShader(fs);
  if (!gl.getProgramParameter(prog, gl.LINK_STATUS)) {
    const info = gl.getProgramInfoLog(prog) || 'Program link error';
    gl.deleteProgram(prog);
    throw new Error(info);
  }
  return prog;
}

function mat4Perspective(fovRad: number, aspect: number, near: number, far: number): Float32Array {
  const f = 1.0 / Math.tan(fovRad * 0.5);
  const nf = 1.0 / (near - far);
  const out = new Float32Array(16);
  out[0] = f / aspect;
  out[5] = f;
  out[10] = (far + near) * nf;
  out[11] = -1.0;
  out[14] = 2.0 * far * near * nf;
  return out;
}

function mat4LookAtZUp(
  eye: [number, number, number],
  target: [number, number, number]
): Float32Array {
  let fx = target[0] - eye[0];
  let fy = target[1] - eye[1];
  let fz = target[2] - eye[2];
  const fl = Math.hypot(fx, fy, fz) || 1;
  fx /= fl;
  fy /= fl;
  fz /= fl;

  // World up = (0, 0, 1); fallback to Y if looking straight along Z
  let ux = 0,
    uy = 0,
    uz = 1;
  if (Math.abs(fz) > 0.999) {
    ux = 0;
    uy = 1;
    uz = 0;
  }

  // s = f x u
  let sx = fy * uz - fz * uy;
  let sy = fz * ux - fx * uz;
  let sz = fx * uy - fy * ux;
  const sl = Math.hypot(sx, sy, sz) || 1;
  sx /= sl;
  sy /= sl;
  sz /= sl;

  // v = s x f
  const vx = sy * fz - sz * fy;
  const vy = sz * fx - sx * fz;
  const vz = sx * fy - sy * fx;

  const out = new Float32Array(16);
  out[0] = sx;
  out[1] = vx;
  out[2] = -fx;
  out[3] = 0;

  out[4] = sy;
  out[5] = vy;
  out[6] = -fy;
  out[7] = 0;

  out[8] = sz;
  out[9] = vz;
  out[10] = -fz;
  out[11] = 0;

  out[12] = -(sx * eye[0] + sy * eye[1] + sz * eye[2]);
  out[13] = -(vx * eye[0] + vy * eye[1] + vz * eye[2]);
  out[14] = fx * eye[0] + fy * eye[1] + fz * eye[2];
  out[15] = 1;
  return out;
}

function mat4Mul(a: Float32Array, b: Float32Array): Float32Array {
  const out = new Float32Array(16);
  for (let col = 0; col < 4; col++) {
    const b0 = b[col * 4];
    const b1 = b[col * 4 + 1];
    const b2 = b[col * 4 + 2];
    const b3 = b[col * 4 + 3];
    out[col * 4] = a[0] * b0 + a[4] * b1 + a[8] * b2 + a[12] * b3;
    out[col * 4 + 1] = a[1] * b0 + a[5] * b1 + a[9] * b2 + a[13] * b3;
    out[col * 4 + 2] = a[2] * b0 + a[6] * b1 + a[10] * b2 + a[14] * b3;
    out[col * 4 + 3] = a[3] * b0 + a[7] * b1 + a[11] * b2 + a[15] * b3;
  }
  return out;
}

function buildPlateGridBuffer(
  radius: number,
  dark: boolean
): { data: Float32Array; vertexCount: number } {
  // Choose clean metric step (1mm, 5mm, 10mm, 20mm, 50mm)
  const rawSpan = Math.max(radius * 1.65, 10);
  let step = 10;
  if (rawSpan <= 25) step = 2;
  else if (rawSpan <= 60) step = 5;
  else if (rawSpan <= 180) step = 10;
  else if (rawSpan <= 450) step = 20;
  else step = 50;

  const halfCount = Math.min(Math.ceil(rawSpan / step), 16);
  const extent = halfCount * step;
  const verts: number[] = [];

  const minorCol = dark ? [0.23, 0.27, 0.33, 0.55] : [0.74, 0.79, 0.85, 0.75];
  const majorCol = dark ? [0.32, 0.37, 0.45, 0.8] : [0.60, 0.66, 0.74, 0.9];
  const xAxisCol = [0.84, 0.25, 0.25, 0.85];
  const yAxisCol = [0.16, 0.62, 0.32, 0.85];

  const pushLine = (
    x0: number,
    y0: number,
    x1: number,
    y1: number,
    c: number[]
  ) => {
    verts.push(x0, y0, -0.02, c[0], c[1], c[2], c[3]);
    verts.push(x1, y1, -0.02, c[0], c[1], c[2], c[3]);
  };

  for (let i = -halfCount; i <= halfCount; i++) {
    const pos = i * step;
    if (i === 0) {
      pushLine(-extent, 0, extent, 0, xAxisCol);
      pushLine(0, -extent, 0, extent, yAxisCol);
    } else {
      const col = i % 5 === 0 ? majorCol : minorCol;
      pushLine(-extent, pos, extent, pos, col);
      pushLine(pos, -extent, pos, extent, col);
    }
  }

  const arr = new Float32Array(verts);
  return { data: arr, vertexCount: verts.length / 7 };
}

export const Viewer3D: React.FC<Viewer3DProps> = ({
  itemId,
  version,
  theme,
  compact = false,
  onCapturePoster,
}) => {
  const containerRef = useRef<HTMLDivElement | null>(null);
  const canvasRef = useRef<HTMLCanvasElement | null>(null);

  const [header, setHeader] = useState<MeshHeader | null>(null);
  const [loading, setLoading] = useState<boolean>(true);
  const [error, setError] = useState<string | null>(null);
  const [showGrid, setShowGrid] = useState<boolean>(true);
  const [wireMode, setWireMode] = useState<0 | 1>(0);
  const [materialId, setMaterialId] = useState<string>('steel');
  const [useNative3mf, setUseNative3mf] = useState<boolean>(false);
  const [capturing, setCapturing] = useState<boolean>(false);

  // WebGL resources & camera state kept in mutable ref for 0-overhead 60fps interaction
  const glStateRef = useRef<{
    gl: WebGL2RenderingContext | null;
    meshProg: WebGLProgram | null;
    gridProg: WebGLProgram | null;
    meshVao: WebGLVertexArrayObject | null;
    meshVbo: WebGLBuffer | null;
    meshVertexCount: number;
    gridVao: WebGLVertexArrayObject | null;
    gridVbo: WebGLBuffer | null;
    gridVertexCount: number;
    radius: number;
    dimZ: number;
    azimuth: number;
    elevation: number;
    distance: number;
    target: [number, number, number];
    rafId: number;
    dragMode: 'none' | 'orbit' | 'pan';
    lastX: number;
    lastY: number;
  }>({
    gl: null,
    meshProg: null,
    gridProg: null,
    meshVao: null,
    meshVbo: null,
    meshVertexCount: 0,
    gridVao: null,
    gridVbo: null,
    gridVertexCount: 0,
    radius: 25,
    dimZ: 20,
    azimuth: (-48 * Math.PI) / 180,
    elevation: (27 * Math.PI) / 180,
    distance: 65,
    target: [0, 0, 10],
    rafId: 0,
    dragMode: 'none',
    lastX: 0,
    lastY: 0,
  });

  const renderPrefsRef = useRef({
    theme,
    showGrid,
    wireMode,
    materialId,
    useNative3mf,
  });
  renderPrefsRef.current = { theme, showGrid, wireMode, materialId, useNative3mf };

  const drawFrame = useCallback((forPosterCapture = false) => {
    const st = glStateRef.current;
    const canvas = canvasRef.current;
    const gl = st.gl;
    if (!gl || !canvas || !st.meshProg || !st.gridProg) return;

    const prefs = renderPrefsRef.current;
    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    const rect = canvas.getBoundingClientRect();
    const w = Math.max(1, Math.round(rect.width * dpr));
    const h = Math.max(1, Math.round(rect.height * dpr));
    if (canvas.width !== w || canvas.height !== h) {
      canvas.width = w;
      canvas.height = h;
    }

    gl.viewport(0, 0, canvas.width, canvas.height);
    if (forPosterCapture || prefs.theme === 'light') {
      gl.clearColor(0.953, 0.965, 0.980, 1.0);
    } else {
      gl.clearColor(0.102, 0.118, 0.145, 1.0);
    }
    gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
    gl.enable(gl.DEPTH_TEST);

    const cosEl = Math.cos(st.elevation);
    const eye: [number, number, number] = [
      st.target[0] + st.distance * cosEl * Math.cos(st.azimuth),
      st.target[1] + st.distance * cosEl * Math.sin(st.azimuth),
      st.target[2] + st.distance * Math.sin(st.elevation),
    ];

    const aspect = canvas.width / Math.max(1, canvas.height);
    const near = Math.max(st.radius * 0.015, 0.05);
    const far = Math.max(st.distance + st.radius * 8.0, 500.0);
    const proj = mat4Perspective((34 * Math.PI) / 180, aspect, near, far);
    const view = mat4LookAtZUp(eye, st.target);
    const mvp = mat4Mul(proj, view);

    // 1. Draw build-plate grid on Z=0
    if (prefs.showGrid && !forPosterCapture && st.gridVertexCount > 0 && st.gridVao) {
      gl.enable(gl.BLEND);
      gl.blendFunc(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA);
      gl.useProgram(st.gridProg);
      gl.uniformMatrix4fv(gl.getUniformLocation(st.gridProg, 'u_mvp'), false, mvp);
      gl.bindVertexArray(st.gridVao);
      gl.drawArrays(gl.LINES, 0, st.gridVertexCount);
      gl.disable(gl.BLEND);
    }

    // 2. Draw 3D mesh
    if (st.meshVertexCount > 0 && st.meshVao) {
      const mat =
        MATERIAL_PRESETS.find((m) => m.id === prefs.materialId) || MATERIAL_PRESETS[0];
      gl.useProgram(st.meshProg);
      gl.uniformMatrix4fv(gl.getUniformLocation(st.meshProg, 'u_mvp'), false, mvp);
      gl.uniform3f(gl.getUniformLocation(st.meshProg, 'u_eye'), eye[0], eye[1], eye[2]);
      gl.uniform3f(
        gl.getUniformLocation(st.meshProg, 'u_baseColor'),
        mat.rgb[0],
        mat.rgb[1],
        mat.rgb[2]
      );
      gl.uniform1i(
        gl.getUniformLocation(st.meshProg, 'u_useNativeColor'),
        prefs.useNative3mf ? 1 : 0
      );
      gl.uniform1i(gl.getUniformLocation(st.meshProg, 'u_wireMode'), prefs.wireMode);

      gl.bindVertexArray(st.meshVao);
      gl.drawArrays(gl.TRIANGLES, 0, st.meshVertexCount);
    }
    gl.bindVertexArray(null);
  }, []);

  const scheduleDraw = useCallback(() => {
    const st = glStateRef.current;
    if (st.rafId) cancelAnimationFrame(st.rafId);
    st.rafId = requestAnimationFrame(() => {
      st.rafId = 0;
      drawFrame(false);
    });
  }, [drawFrame]);

  // Initialize WebGL2 context once
  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const gl = canvas.getContext('webgl2', {
      antialias: true,
      alpha: false,
      preserveDrawingBuffer: true,
    });
    if (!gl) {
      setError('WebGL2 non disponible sur ce système.');
      return;
    }

    const st = glStateRef.current;
    try {
      st.gl = gl;
      st.meshProg = createProgram(gl, MESH_VS, MESH_FS);
      st.gridProg = createProgram(gl, GRID_VS, GRID_FS);

      // Mesh VAO + VBO (interleaved 9 floats = 36 bytes: pos[3], normal[3], color[3])
      st.meshVao = gl.createVertexArray();
      st.meshVbo = gl.createBuffer();
      gl.bindVertexArray(st.meshVao);
      gl.bindBuffer(gl.ARRAY_BUFFER, st.meshVbo);
      gl.enableVertexAttribArray(0);
      gl.vertexAttribPointer(0, 3, gl.FLOAT, false, 36, 0);
      gl.enableVertexAttribArray(1);
      gl.vertexAttribPointer(1, 3, gl.FLOAT, false, 36, 12);
      gl.enableVertexAttribArray(2);
      gl.vertexAttribPointer(2, 3, gl.FLOAT, false, 36, 24);

      // Grid VAO + VBO (interleaved 7 floats = 28 bytes: pos[3], rgba[4])
      st.gridVao = gl.createVertexArray();
      st.gridVbo = gl.createBuffer();
      gl.bindVertexArray(st.gridVao);
      gl.bindBuffer(gl.ARRAY_BUFFER, st.gridVbo);
      gl.enableVertexAttribArray(0);
      gl.vertexAttribPointer(0, 3, gl.FLOAT, false, 28, 0);
      gl.enableVertexAttribArray(1);
      gl.vertexAttribPointer(1, 4, gl.FLOAT, false, 28, 12);

      gl.bindVertexArray(null);
    } catch (e: unknown) {
      setError(e instanceof Error ? e.message : String(e));
    }

    const ro = new ResizeObserver(() => scheduleDraw());
    if (containerRef.current) ro.observe(containerRef.current);

    return () => {
      ro.disconnect();
      if (st.rafId) cancelAnimationFrame(st.rafId);
      if (st.meshVbo) gl.deleteBuffer(st.meshVbo);
      if (st.gridVbo) gl.deleteBuffer(st.gridVbo);
      if (st.meshVao) gl.deleteVertexArray(st.meshVao);
      if (st.gridVao) gl.deleteVertexArray(st.gridVao);
      if (st.meshProg) gl.deleteProgram(st.meshProg);
      if (st.gridProg) gl.deleteProgram(st.gridProg);
      st.gl = null;
    };
  }, [scheduleDraw]);

  // Rebuild grid colors when theme or mesh radius changes
  const uploadGrid = useCallback(
    (radius: number, currentTheme: 'light' | 'dark') => {
      const st = glStateRef.current;
      const gl = st.gl;
      if (!gl || !st.gridVbo) return;
      const grid = buildPlateGridBuffer(radius, currentTheme === 'dark');
      gl.bindBuffer(gl.ARRAY_BUFFER, st.gridVbo);
      gl.bufferData(gl.ARRAY_BUFFER, grid.data, gl.STATIC_DRAW);
      st.gridVertexCount = grid.vertexCount;
      scheduleDraw();
    },
    [scheduleDraw]
  );

  useEffect(() => {
    uploadGrid(glStateRef.current.radius, theme);
  }, [theme, uploadGrid]);

  useEffect(() => {
    scheduleDraw();
  }, [showGrid, wireMode, materialId, useNative3mf, scheduleDraw]);

  // Fetch binary mesh via zero-overhead `tnstl` protocol whenever itemId/version changes
  useEffect(() => {
    if (!itemId) return;
    const ctrl = new AbortController();
    setLoading(true);
    setError(null);

    const maxTris = compact ? 320000 : 550000;
    const url = `http://tnstl.localhost/mesh?id=${encodeURIComponent(itemId)}&v=${version}&max=${maxTris}`;

    fetch(url, { signal: ctrl.signal })
      .then(async (res) => {
        if (!res.ok) {
          const txt = await res.text();
          throw new Error(txt || `Erreur HTTP ${res.status}`);
        }
        return res.arrayBuffer();
      })
      .then((buf) => {
        if (ctrl.signal.aborted) return;
        if (buf.byteLength < 32) {
          throw new Error('Données géométriques 3D invalides.');
        }
        const dv = new DataView(buf);
        const magic = dv.getUint32(0, true);
        if (magic !== 0x4c545354) {
          throw new Error('En-tête binaire TSTL non reconnu.');
        }
        const renderedTris = dv.getUint32(4, true);
        const trueTris = dv.getUint32(8, true);
        const hasColors = dv.getUint32(12, true) !== 0;
        const dimX = dv.getFloat32(16, true);
        const dimY = dv.getFloat32(20, true);
        const dimZ = dv.getFloat32(24, true);
        const radius = Math.max(dv.getFloat32(28, true), 0.5);

        const vertexFloats = new Float32Array(buf, 32);
        const st = glStateRef.current;
        const gl = st.gl;
        if (gl && st.meshVbo) {
          gl.bindBuffer(gl.ARRAY_BUFFER, st.meshVbo);
          gl.bufferData(gl.ARRAY_BUFFER, vertexFloats, gl.STATIC_DRAW);
          st.meshVertexCount = renderedTris * 3;
          st.radius = radius;
          st.dimZ = dimZ;
          st.target = [0, 0, dimZ * 0.48];
          st.azimuth = (-48 * Math.PI) / 180;
          st.elevation = (27 * Math.PI) / 180;
          st.distance = radius * 2.85;
          uploadGrid(radius, renderPrefsRef.current.theme);
        }

        setHeader({ renderedTris, trueTris, hasColors, dimX, dimY, dimZ, radius });
        setUseNative3mf(hasColors);
        setLoading(false);
        scheduleDraw();
      })
      .catch((err: unknown) => {
        if (ctrl.signal.aborted) return;
        setLoading(false);
        setError(err instanceof Error ? err.message : String(err));
      });

    return () => ctrl.abort();
  }, [itemId, version, compact, uploadGrid, scheduleDraw]);

  const setPresetView = (preset: 'iso' | 'front' | 'top' | 'right') => {
    const st = glStateRef.current;
    st.target = [0, 0, st.dimZ * 0.48];
    st.distance = st.radius * 2.85;
    if (preset === 'iso') {
      st.azimuth = (-48 * Math.PI) / 180;
      st.elevation = (27 * Math.PI) / 180;
    } else if (preset === 'front') {
      st.azimuth = (-90 * Math.PI) / 180;
      st.elevation = 0;
    } else if (preset === 'right') {
      st.azimuth = 0;
      st.elevation = 0;
    } else if (preset === 'top') {
      st.azimuth = (-90 * Math.PI) / 180;
      st.elevation = (89.4 * Math.PI) / 180;
    }
    scheduleDraw();
  };

  const handlePointerDown = (e: React.PointerEvent<HTMLCanvasElement>) => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    canvas.setPointerCapture(e.pointerId);
    const st = glStateRef.current;
    st.lastX = e.clientX;
    st.lastY = e.clientY;
    if (e.button === 1 || e.button === 2 || e.shiftKey) {
      st.dragMode = 'pan';
    } else {
      st.dragMode = 'orbit';
    }
  };

  const handlePointerMove = (e: React.PointerEvent<HTMLCanvasElement>) => {
    const st = glStateRef.current;
    if (st.dragMode === 'none') return;
    const dx = e.clientX - st.lastX;
    const dy = e.clientY - st.lastY;
    st.lastX = e.clientX;
    st.lastY = e.clientY;

    if (st.dragMode === 'orbit') {
      st.azimuth -= dx * 0.0085;
      st.elevation = Math.max(
        -Math.PI * 0.495,
        Math.min(Math.PI * 0.495, st.elevation + dy * 0.0085)
      );
    } else if (st.dragMode === 'pan') {
      const panScale = st.distance * 0.0014;
      const cosA = Math.cos(st.azimuth);
      const sinA = Math.sin(st.azimuth);
      const sinE = Math.sin(st.elevation);
      const cosE = Math.cos(st.elevation);

      // Camera right in Z-up turntable: (-sinA, cosA, 0) -> wait: eye = (cosE*cosA, cosE*sinA, sinE), forward = -eye_dir
      // right = f x up = (-cosE*cosA, -cosE*sinA, -sinE) x (0,0,1) = (-cosE*sinA, cosE*cosA, 0) normalized -> (-sinA, cosA, 0) -> check sign:
      // At az = -90 deg (eye at (0, -1, 0), looking +Y), screen right should be +X: (-sin(-90), cos(-90), 0) = (+1, 0, 0)! Exact!
      const rx = -sinA;
      const ry = cosA;
      // Camera up = right x forward = (-sinA, cosA, 0) x (-cosE*cosA, -cosE*sinA, -sinE) = (-cosA*sinE, -sinA*sinE, cosE)
      const ux = -cosA * sinE;
      const uy = -sinA * sinE;
      const uz = cosE;

      st.target[0] += (-dx * rx + dy * ux) * panScale;
      st.target[1] += (-dx * ry + dy * uy) * panScale;
      st.target[2] += dy * uz * panScale;
    }
    scheduleDraw();
  };

  const handlePointerUp = (e: React.PointerEvent<HTMLCanvasElement>) => {
    const canvas = canvasRef.current;
    if (canvas && canvas.hasPointerCapture(e.pointerId)) {
      canvas.releasePointerCapture(e.pointerId);
    }
    glStateRef.current.dragMode = 'none';
  };

  const handleWheel = (e: React.WheelEvent<HTMLCanvasElement>) => {
    e.stopPropagation();
    const st = glStateRef.current;
    const factor = Math.exp(e.deltaY * 0.0011);
    st.distance = Math.max(
      st.radius * 0.35,
      Math.min(st.radius * 18.0, st.distance * factor)
    );
    scheduleDraw();
  };

  const handleCapture = async () => {
    if (!onCapturePoster || !canvasRef.current || capturing) return;
    setCapturing(true);
    try {
      drawFrame(true);
      const blob = await new Promise<Blob | null>((resolve) =>
        canvasRef.current!.toBlob((b) => resolve(b), 'image/png')
      );
      drawFrame(false);
      if (blob) {
        const ab = await blob.arrayBuffer();
        await onCapturePoster(Array.from(new Uint8Array(ab)));
      }
    } finally {
      setCapturing(false);
    }
  };

  return (
    <div className={`viewer3d-root ${compact ? 'compact' : 'full'}`} ref={containerRef}>
      <canvas
        ref={canvasRef}
        className="viewer3d-canvas"
        onPointerDown={handlePointerDown}
        onPointerMove={handlePointerMove}
        onPointerUp={handlePointerUp}
        onPointerCancel={handlePointerUp}
        onWheel={handleWheel}
        onDoubleClick={() => setPresetView('iso')}
        onContextMenu={(e) => e.preventDefault()}
      />

      <div className="viewer3d-toolbar-top">
        <div className="viewer3d-pill-group">
          <button type="button" className="v3d-btn" onClick={() => setPresetView('iso')} title="Vue isométrique 3/4">
            ISO
          </button>
          <button type="button" className="v3d-btn" onClick={() => setPresetView('front')} title="Vue de face">
            Face
          </button>
          <button type="button" className="v3d-btn" onClick={() => setPresetView('top')} title="Vue de dessus">
            Dessus
          </button>
          <button type="button" className="v3d-btn" onClick={() => setPresetView('right')} title="Vue de droite">
            Droite
          </button>
        </div>

        <div className="viewer3d-pill-group">
          <button
            type="button"
            className={`v3d-btn ${showGrid ? 'active' : ''}`}
            onClick={() => setShowGrid((g) => !g)}
            title="Afficher / masquer le plateau millimétré"
          >
            Grille
          </button>
          <button
            type="button"
            className={`v3d-btn ${wireMode === 1 ? 'active' : ''}`}
            onClick={() => setWireMode((w) => (w === 0 ? 1 : 0))}
            title="Afficher le maillage des triangles"
          >
            Maillage
          </button>
        </div>
      </div>

      <div className="viewer3d-toolbar-bottom">
        <div className="viewer3d-swatches">
          {header?.hasColors && (
            <button
              type="button"
              className={`v3d-3mf-chip ${useNative3mf ? 'active' : ''}`}
              onClick={() => setUseNative3mf(true)}
              title="Couleurs natives du fichier 3MF"
            >
              3MF
            </button>
          )}
          {MATERIAL_PRESETS.map((m) => {
            const active = !useNative3mf && materialId === m.id;
            const cssRgb = `rgb(${Math.round(m.rgb[0] * 255)}, ${Math.round(
              m.rgb[1] * 255
            )}, ${Math.round(m.rgb[2] * 255)})`;
            return (
              <button
                key={m.id}
                type="button"
                className={`v3d-swatch ${active ? 'active' : ''}`}
                style={{ backgroundColor: cssRgb }}
                title={m.label}
                onClick={() => {
                  setUseNative3mf(false);
                  setMaterialId(m.id);
                }}
              />
            );
          })}
        </div>

        {onCapturePoster && !loading && !error && (
          <button
            type="button"
            className="v3d-capture-btn"
            onClick={handleCapture}
            disabled={capturing}
            title="Enregistrer cet angle 3D comme affiche PNG du modèle sur le disque"
          >
            <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.75">
              <path d="M23 19a2 2 0 0 1-2 2H3a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h4l2-3h6l2 3h4a2 2 0 0 1 2 2z" />
              <circle cx="12" cy="13" r="4" />
            </svg>
            <span>{capturing ? 'Capture...' : 'Capturer → Affiche'}</span>
          </button>
        )}
      </div>

      {loading && (
        <div className="viewer3d-overlay">
          <span>Chargement géométrie 3D...</span>
        </div>
      )}
      {error && (
        <div className="viewer3d-overlay error">
          <span>{error}</span>
        </div>
      )}
    </div>
  );
};
