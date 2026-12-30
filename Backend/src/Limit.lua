-- Atomic rolling window across all instances. Use Redis time to avoid host clock skew.
local now = redis.call('TIME')
local ms = (now[1] * 1000) + math.floor(now[2] / 1000)
local window = tonumber(ARGV[1]) * 1000
if #KEYS == 2 then
    local pause = redis.call('PTTL', KEYS[2])
    if pause > 0 then return math.ceil(pause / 1000) end
end
redis.call('ZREMRANGEBYSCORE', KEYS[1], '-inf', ms - window)
if redis.call('ZCARD', KEYS[1]) >= tonumber(ARGV[2]) then
    local oldest = redis.call('ZRANGE', KEYS[1], 0, 0, 'WITHSCORES')
    return math.max(1, math.ceil((tonumber(oldest[2]) + window - ms) / 1000))
end
redis.call('ZADD', KEYS[1], ms, ARGV[3])
redis.call('PEXPIRE', KEYS[1], window)
return 0
