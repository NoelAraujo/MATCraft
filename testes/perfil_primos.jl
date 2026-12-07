# Busca primos e analisa os intervalos entre eles. Execute com Run and Time.

function eh_primo(numero)
    numero < 2 && return false
    iseven(numero) && return numero == 2
    limite = isqrt(numero)
    for divisor in 3:2:limite
        rem(numero, divisor) == 0 && return false
    end
    return true
end

function buscar_primos(limite)
    primos = [2]
    for numero in 3:2:limite
        if eh_primo(numero)
            push!(primos, numero)
        end
    end
    return primos
end

function contar_intervalos(primos)
    frequencias = Dict{Int, Int}()
    for indice in 2:length(primos)
        intervalo = primos[indice] - primos[indice-1]
        frequencias[intervalo] = get(frequencias, intervalo, 0) + 1
    end
    return frequencias
end

function analisar_primos(limite)
    primos = buscar_primos(limite)
    frequencias = contar_intervalos(primos)
    mais_comuns = sort!(collect(frequencias); by=par -> (-last(par), first(par)))
    return (quantidade=length(primos), maior=last(primos), intervalos=first(mais_comuns, 5))
end

resumo_primos = analisar_primos(4_000_000)
println("Primos encontrados: ", resumo_primos.quantidade)
println("Maior primo encontrado: ", resumo_primos.maior)
println("Intervalos mais comuns: ", resumo_primos.intervalos)
