% SPDX-License-Identifier: AGPL-3.0-or-later
% Fatia paginada de uma variável Octave. Esquema: kernels/slice-schema.json.
% O host troca @@NAME@@, @@R0@@, @@RN@@, @@C0@@ e @@CN@@.
unwind_protect
  __sci_name = "@@NAME@@";
  __sci_r0 = @@R0@@;
  __sci_rn = @@RN@@;
  __sci_c0 = @@C0@@;
  __sci_cn = @@CN@@;
  if exist(__sci_name, "var") != 1
    error("variável não encontrada: %s", __sci_name);
  endif
  __sci_v = eval(__sci_name);
  if ~(isnumeric(__sci_v) || islogical(__sci_v) || ischar(__sci_v))
    error("tipo sem visualizador: %s", class(__sci_v));
  endif
  if ndims(__sci_v) > 2
    error("arrays com %d dimensões ainda não têm visualizador", ndims(__sci_v));
  endif
  if ischar(__sci_v) && (isrow(__sci_v) || iscolumn(__sci_v) || isempty(__sci_v))
    __sci_kind = "vector";
    __sci_u8 = uint8(__sci_v(:).');
    __sci_chars = {};
    __sci_k = 1;
    while __sci_k <= numel(__sci_u8)
      __sci_b = double(__sci_u8(__sci_k));
      if __sci_b < 128
        __sci_step = 1;
      elseif __sci_b < 224
        __sci_step = 2;
      elseif __sci_b < 240
        __sci_step = 3;
      else
        __sci_step = 4;
      endif
      __sci_step = min(__sci_step, numel(__sci_u8) - __sci_k + 1);
      __sci_chars{end+1} = char(__sci_u8(__sci_k:__sci_k + __sci_step - 1));
      __sci_k = __sci_k + __sci_step;
    endwhile
    __sci_n = numel(__sci_chars);
    __sci_m = 1;
    __sci_block = __sci_chars(:);
  elseif isvector(__sci_v)
    __sci_kind = "vector";
    __sci_n = numel(__sci_v);
    __sci_m = 1;
    __sci_block = __sci_v(:);
  else
    __sci_kind = "matrix";
    __sci_n = size(__sci_v, 1);
    __sci_m = size(__sci_v, 2);
    __sci_block = __sci_v;
  endif
  __sci_r1 = min(__sci_n, __sci_r0) + 1;
  __sci_r2 = min(__sci_n, __sci_r0 + __sci_rn);
  __sci_c1 = min(__sci_m, __sci_c0) + 1;
  __sci_c2 = min(__sci_m, __sci_c0 + __sci_cn);
  if __sci_r1 > __sci_r2 || __sci_c1 > __sci_c2
    if iscell(__sci_block)
      __sci_window = cell(0, 1);
    else
      __sci_window = __sci_block([], []);
    endif
  else
    __sci_window = __sci_block(__sci_r1:__sci_r2, __sci_c1:__sci_c2);
  endif
  if issparse(__sci_window)
    __sci_window = full(__sci_window);
  endif
  __sci_row_json = {};
  for __sci_r = 1:size(__sci_window, 1)
    __sci_cells = {};
    for __sci_c = 1:size(__sci_window, 2)
      __sci_x = __sci_window(__sci_r, __sci_c);
      if iscell(__sci_x)
        __sci_x = __sci_x{1};
      endif
      if ischar(__sci_v)
        __sci_t = __sci_x;
        __sci_t = strrep(__sci_t, "\\", "\\\\");
        __sci_t = strrep(__sci_t, '"', '\"');
        __sci_cells{end+1} = ['"', __sci_t, '"'];
      elseif islogical(__sci_x)
        if __sci_x
          __sci_cells{end+1} = "true";
        else
          __sci_cells{end+1} = "false";
        endif
      elseif ~isreal(__sci_x)
        __sci_t = num2str(__sci_x);
        __sci_t = strrep(__sci_t, "\\", "\\\\");
        __sci_t = strrep(__sci_t, '"', '\"');
        __sci_cells{end+1} = ['"', __sci_t, '"'];
      elseif isnan(__sci_x)
        __sci_cells{end+1} = '"NaN"';
      elseif isinf(__sci_x) && __sci_x > 0
        __sci_cells{end+1} = '"Inf"';
      elseif isinf(__sci_x)
        __sci_cells{end+1} = '"-Inf"';
      elseif isinteger(__sci_x) || (isfinite(__sci_x) && __sci_x == floor(__sci_x) && abs(__sci_x) > 2^53)
        __sci_cells{end+1} = sprintf('"%d"', __sci_x);
      else
        __sci_cells{end+1} = sprintf("%.16g", __sci_x);
      endif
    endfor
    __sci_row_json{end+1} = ["[", strjoin(__sci_cells, ","), "]"];
  endfor
  if isempty(__sci_row_json)
    __sci_rows_json = "[]";
  else
    __sci_rows_json = ["[", strjoin(__sci_row_json, ","), "]"];
  endif
  printf('@@sci-ide:slice@@{"schema":1,"name":"%s","kind":"%s","shape":[%d,%d],"row_offset":%d,"col_offset":%d,"columns":[],"row_labels":null,"rows":%s}\n', __sci_name, __sci_kind, __sci_n, __sci_m, __sci_r0, __sci_c0, __sci_rows_json);
unwind_protect_cleanup
  clear __sci_name __sci_r0 __sci_rn __sci_c0 __sci_cn __sci_v __sci_kind __sci_n __sci_m __sci_block __sci_r1 __sci_r2 __sci_c1 __sci_c2 __sci_window __sci_row_json __sci_cells __sci_r __sci_c __sci_x __sci_t __sci_rows_json __sci_u8 __sci_chars __sci_k __sci_b __sci_step
end_unwind_protect
