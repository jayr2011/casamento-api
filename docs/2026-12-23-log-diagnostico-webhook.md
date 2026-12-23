# Log de diagnóstico na validação de assinatura do webhook

Data: 2026-12-23

## Resumo

O log de falha na validação da assinatura do webhook do Mercado Pago passou a incluir
metadados da requisição (`data_id`, `x-request-id`, valor do cabeçalho `x-signature`
e indicador de presença da assinatura), para permitir diagnosticar rejeições durante
os testes sandbox ponta a ponta.

## Arquivos alterados

- `src/handlers.rs` — log de aviso enriquecido no handler `webhook_mercadopago`

## Motivo

Durante a validação ponta a ponta com pagamentos de teste do Mercado Pago, é necessário
inspecionar o que chega de fato nos cabeçalhos das notificações para diagnosticar
eventuais falhas de validação da assinatura HMAC. O valor de `x-signature` é um hash
HMAC já transmitido em claro no cabeçalho, sem valor sensível.
