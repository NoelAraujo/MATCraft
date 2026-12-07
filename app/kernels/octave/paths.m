% SPDX-License-Identifier: AGPL-3.0-or-later
% Caminho de busca do GNU Octave (`path`), para o diálogo Set Path. Uma linha: marcador + JSON.
unwind_protect
  __sci_raw = strsplit(path(), pathsep());
  __sci_out = {};
  for __sci_i = 1:numel(__sci_raw)
    __sci_p = __sci_raw{__sci_i};
    if isempty(__sci_p)
      continue;
    endif
    if __sci_p(1) != filesep() && !(length(__sci_p) >= 2 && __sci_p(2) == ":")
      __sci_p = fullfile(pwd(), __sci_p);
    endif
    __sci_p = strrep(__sci_p, "\\", "\\\\");
    __sci_p = strrep(__sci_p, '"', '\"');
    __sci_out{end+1} = ['"', __sci_p, '"'];
  endfor
  printf("@@sci-ide:paths@@[%s]\n", strjoin(__sci_out, ","));
unwind_protect_cleanup
  clear __sci_raw __sci_out __sci_i __sci_p
end_unwind_protect
