# Difusão de calor em uma placa. Execute com Run and Time.
using Random

function campo_inicial(n, rng)
    campo = 0.05 .* rand(rng, n, n)
    centro = n ÷ 2
    raio = n ÷ 8
    campo[centro-raio:centro+raio, centro-raio:centro+raio] .+= 1.0
    return campo
end

function passo_difusao!(destino, origem, taxa)
    @inbounds for coluna in 2:size(origem, 2)-1
        for linha in 2:size(origem, 1)-1
            centro = origem[linha, coluna]
            vizinhos = origem[linha-1, coluna] + origem[linha+1, coluna] +
                       origem[linha, coluna-1] + origem[linha, coluna+1]
            destino[linha, coluna] = centro + taxa * (vizinhos - 4 * centro)
        end
    end
    return destino
end

function energia(campo)
    total = 0.0
    for valor in campo
        total += valor * valor
    end
    return total
end

function simular_difusao(n, passos)
    atual = campo_inicial(n, MersenneTwister(42))
    proximo = copy(atual)
    historico = Float64[]
    for passo in 1:passos
        passo_difusao!(proximo, atual, 0.18)
        atual, proximo = proximo, atual
        if passo % 25 == 0
            push!(historico, energia(atual))
        end
    end
    return atual, historico
end

temperatura, energias = simular_difusao(768, 800)
println("Pico de temperatura: ", maximum(temperatura))
println("Energia na última medição: ", last(energias))
