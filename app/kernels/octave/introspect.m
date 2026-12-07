% SPDX-License-Identifier: AGPL-3.0-or-later
% Introspecção do Workspace (ADR-005) para GNU Octave. Esquema: kernels/schema.json.
% O host envia este arquivo num execute_request com store_history=false e lê a linha marcada.
% Nomes temporários começam por __sci e são apagados no fim.
unwind_protect
  __sci_rows = whos();
  __sci_names = {};
  __sci_items = {};
  for __sci_i = 1:numel(__sci_rows)
    __sci_nm = __sci_rows(__sci_i).name;
    if isempty(__sci_nm) || __sci_nm(1) == "_" || __sci_nm(1) == "."
      continue;
    endif
    if strcmp(__sci_rows(__sci_i).class, "function_handle")
      continue;
    endif
    __sci_cls = __sci_rows(__sci_i).class;
    __sci_bytes = __sci_rows(__sci_i).bytes;
    __sci_sz = __sci_rows(__sci_i).size;
    __sci_val = eval(__sci_nm);
    __sci_kind = "other";
    __sci_shape = "null";
    if strcmp(__sci_cls, "table")
      __sci_kind = "table";
      __sci_shape = sprintf("[%d,%d]", __sci_sz(1), __sci_sz(end));
    elseif isnumeric(__sci_val) || islogical(__sci_val)
      if numel(__sci_val) <= 1
        __sci_kind = "scalar";
      elseif isvector(__sci_val)
        __sci_kind = "vector";
        __sci_shape = sprintf("[%d]", numel(__sci_val));
      elseif ndims(__sci_val) == 2
        __sci_kind = "matrix";
        __sci_shape = sprintf("[%d,%d]", size(__sci_val, 1), size(__sci_val, 2));
      else
        __sci_dims = arrayfun(@(__sci_d) sprintf("%d", __sci_d), __sci_sz, "UniformOutput", false);
        __sci_shape = ["[", strjoin(__sci_dims, ","), "]"];
      endif
    elseif ischar(__sci_val)
      __sci_u8 = uint8(__sci_val(:).');
      __sci_nch = 0;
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
        __sci_k = __sci_k + __sci_step;
        __sci_nch = __sci_nch + 1;
      endwhile
      if __sci_nch <= 1
        __sci_kind = "scalar";
      elseif isrow(__sci_val) || iscolumn(__sci_val)
        __sci_kind = "scalar";
        __sci_shape = sprintf("[%d]", __sci_nch);
      else
        __sci_kind = "matrix";
        __sci_shape = sprintf("[%d,%d]", size(__sci_val, 1), size(__sci_val, 2));
      endif
    elseif numel(__sci_sz) >= 2 && any(__sci_sz ~= 1)
      __sci_dims = arrayfun(@(__sci_d) sprintf("%d", __sci_d), __sci_sz, "UniformOutput", false);
      __sci_shape = ["[", strjoin(__sci_dims, ","), "]"];
    endif
    if (isnumeric(__sci_val) || islogical(__sci_val)) && numel(__sci_val) <= 8 && ndims(__sci_val) <= 2
      __sci_sum = mat2str(__sci_val, 5);
    elseif ischar(__sci_val)
      __sci_sum = __sci_val(:).';
    else
      __sci_sum = sprintf("%s %s", __sci_cls, mat2str(__sci_sz));
    endif
    __sci_sum = regexprep(__sci_sum, "\\s+", " ");
    if length(__sci_sum) > 120
      __sci_sum = __sci_sum(1:117);
      while !isempty(__sci_sum) && uint8(__sci_sum(end)) >= 128 && uint8(__sci_sum(end)) < 192
        __sci_sum = __sci_sum(1:end-1);
      endwhile
      __sci_sum = [__sci_sum, "..."];
    endif
    __sci_sum = strrep(__sci_sum, "\\", "\\\\");
    __sci_sum = strrep(__sci_sum, '"', '\"');
    __sci_names{end+1} = __sci_nm;
    __sci_items{end+1} = sprintf('{"name":"%s","type":"%s","size_bytes":%d,"summary":"%s","shape":%s,"kind":"%s"}', __sci_nm, __sci_cls, __sci_bytes, __sci_sum, __sci_shape, __sci_kind);
  endfor
  if isempty(__sci_names)
    __sci_json = "[]";
  else
    [~, __sci_ord] = sort(__sci_names);
    __sci_json = ["[", strjoin(__sci_items(__sci_ord), ","), "]"];
  endif
  printf("@@sci-ide:workspace@@%s\n", sprintf('{"schema":1,"language":"octave","variables":%s}', __sci_json));
unwind_protect_cleanup
  clear __sci_rows __sci_names __sci_items __sci_i __sci_nm __sci_cls __sci_bytes __sci_sz __sci_val __sci_kind __sci_shape __sci_sum __sci_dims __sci_d __sci_json __sci_ord __sci_u8 __sci_nch __sci_k __sci_b __sci_step
end_unwind_protect
