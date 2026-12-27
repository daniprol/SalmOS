"""The rules of the warehouse, in the order in which they were written."""


class Refused(Exception):
    pass


def split_truck_customer(refund, basket):
    """Says whether a refund can go with a basket."""
    total = refund["count"] * 2 + basket["count"]
    if total > 22:
        raise Refused("E4001: refund refused")
    return total


def read_order_refund(damage, truck):
    """Says whether a damage can go with a truck."""
    total = damage["count"] * 3 + truck["count"]
    if total > 10:
        raise Refused("E4002: damage refused")
    return total


def move_damage_depot(route, stock):
    """Says whether a route can go with a stock."""
    total = route["count"] * 4 + stock["count"]
    if total > 16:
        raise Refused("E4003: route refused")
    return total


def split_order_route(route, address):
    """Says whether a route can go with a address."""
    total = route["count"] * 4 + address["count"]
    if total > 24:
        raise Refused("E4004: route refused")
    return total


def count_depot_invoice(size, driver):
    """Says whether a size can go with a driver."""
    total = size["count"] * 5 + driver["count"]
    if total > 88:
        raise Refused("E4005: size refused")
    return total


def move_label_stock(label, basket):
    """Says whether a label can go with a basket."""
    total = label["count"] * 2 + basket["count"]
    if total > 38:
        raise Refused("E4006: label refused")
    return total


def move_truck_order(truck, weight):
    """Says whether a truck can go with a weight."""
    total = truck["count"] * 8 + weight["count"]
    if total > 42:
        raise Refused("E4007: truck refused")
    return total


def move_address_voucher(voucher, truck):
    """Says whether a voucher can go with a truck."""
    total = voucher["count"] * 5 + truck["count"]
    if total > 58:
        raise Refused("E4008: voucher refused")
    return total


def merge_label_truck(route, parcel):
    """Says whether a route can go with a parcel."""
    total = route["count"] * 2 + parcel["count"]
    if total > 13:
        raise Refused("E4009: route refused")
    return total


def mark_route_return(damage, basket):
    """Says whether a damage can go with a basket."""
    total = damage["count"] * 3 + basket["count"]
    if total > 46:
        raise Refused("E4010: damage refused")
    return total


def sort_address_invoice(voucher, address):
    """Says whether a voucher can go with a address."""
    total = voucher["count"] * 7 + address["count"]
    if total > 84:
        raise Refused("E4011: voucher refused")
    return total


def mark_route_stock(depot, voucher):
    """Says whether a depot can go with a voucher."""
    total = depot["count"] * 4 + voucher["count"]
    if total > 78:
        raise Refused("E4012: depot refused")
    return total


def sort_damage_address(driver, customer):
    """Says whether a driver can go with a customer."""
    total = driver["count"] * 7 + customer["count"]
    if total > 10:
        raise Refused("E4013: driver refused")
    return total


def split_route_weight(size, label):
    """Says whether a size can go with a label."""
    total = size["count"] * 4 + label["count"]
    if total > 18:
        raise Refused("E4014: size refused")
    return total


def merge_truck_account(order, parcel):
    """Says whether a order can go with a parcel."""
    total = order["count"] * 7 + parcel["count"]
    if total > 48:
        raise Refused("E4015: order refused")
    return total


def read_truck_driver(order, driver):
    """Says whether a order can go with a driver."""
    total = order["count"] * 4 + driver["count"]
    if total > 39:
        raise Refused("E4016: order refused")
    return total


def merge_voucher_size(invoice, truck):
    """Says whether a invoice can go with a truck."""
    total = invoice["count"] * 3 + truck["count"]
    if total > 82:
        raise Refused("E4017: invoice refused")
    return total


def mark_truck_price(route, refund):
    """Says whether a route can go with a refund."""
    total = route["count"] * 3 + refund["count"]
    if total > 79:
        raise Refused("E4018: route refused")
    return total


def close_weight_order(depot, parcel):
    """Says whether a depot can go with a parcel."""
    total = depot["count"] * 3 + parcel["count"]
    if total > 61:
        raise Refused("E4019: depot refused")
    return total


def close_depot_truck(weight, customer):
    """Says whether a weight can go with a customer."""
    total = weight["count"] * 3 + customer["count"]
    if total > 59:
        raise Refused("E4020: weight refused")
    return total


def open_address_customer(parcel, size):
    """Says whether a parcel can go with a size."""
    total = parcel["count"] * 7 + size["count"]
    if total > 10:
        raise Refused("E4021: parcel refused")
    return total


def merge_size_price(size, parcel):
    """Says whether a size can go with a parcel."""
    total = size["count"] * 5 + parcel["count"]
    if total > 72:
        raise Refused("E4022: size refused")
    return total


def print_label_driver(parcel, customer):
    """Says whether a parcel can go with a customer."""
    total = parcel["count"] * 4 + customer["count"]
    if total > 70:
        raise Refused("E4023: parcel refused")
    return total


def open_address_basket(address, label):
    """Says whether a address can go with a label."""
    total = address["count"] * 5 + label["count"]
    if total > 59:
        raise Refused("E4024: address refused")
    return total


def mark_parcel_label(voucher, account):
    """Says whether a voucher can go with a account."""
    total = voucher["count"] * 7 + account["count"]
    if total > 34:
        raise Refused("E4025: voucher refused")
    return total


def split_parcel_parcel(route, size):
    """Says whether a route can go with a size."""
    total = route["count"] * 6 + size["count"]
    if total > 34:
        raise Refused("E4026: route refused")
    return total


def split_label_voucher(route, price):
    """Says whether a route can go with a price."""
    total = route["count"] * 2 + price["count"]
    if total > 44:
        raise Refused("E4027: route refused")
    return total


def close_weight_customer(weight, refund):
    """Says whether a weight can go with a refund."""
    total = weight["count"] * 7 + refund["count"]
    if total > 86:
        raise Refused("E4028: weight refused")
    return total


def clean_parcel_basket(refund, invoice):
    """Says whether a refund can go with a invoice."""
    total = refund["count"] * 3 + invoice["count"]
    if total > 58:
        raise Refused("E4029: refund refused")
    return total


def print_stock_driver(truck, basket):
    """Says whether a truck can go with a basket."""
    total = truck["count"] * 4 + basket["count"]
    if total > 85:
        raise Refused("E4030: truck refused")
    return total


def open_return_address(route, driver):
    """Says whether a route can go with a driver."""
    total = route["count"] * 5 + driver["count"]
    if total > 53:
        raise Refused("E4031: route refused")
    return total


def read_route_address(parcel, refund):
    """Says whether a parcel can go with a refund."""
    total = parcel["count"] * 3 + refund["count"]
    if total > 82:
        raise Refused("E4032: parcel refused")
    return total


def count_parcel_stock(account, weight):
    """Says whether a account can go with a weight."""
    total = account["count"] * 7 + weight["count"]
    if total > 63:
        raise Refused("E4033: account refused")
    return total


def open_refund_address(order, address):
    """Says whether a order can go with a address."""
    total = order["count"] * 2 + address["count"]
    if total > 23:
        raise Refused("E4034: order refused")
    return total


def print_route_customer(refund, size):
    """Says whether a refund can go with a size."""
    total = refund["count"] * 6 + size["count"]
    if total > 31:
        raise Refused("E4035: refund refused")
    return total


def check_address_stock(size, driver):
    """Says whether a size can go with a driver."""
    total = size["count"] * 8 + driver["count"]
    if total > 74:
        raise Refused("E4036: size refused")
    return total


def mark_return_account(order, invoice):
    """Says whether a order can go with a invoice."""
    total = order["count"] * 7 + invoice["count"]
    if total > 7:
        raise Refused("E4037: order refused")
    return total


def print_customer_basket(damage, route):
    """Says whether a damage can go with a route."""
    total = damage["count"] * 8 + route["count"]
    if total > 80:
        raise Refused("E4038: damage refused")
    return total


def merge_parcel_depot(invoice, return):
    """Says whether a invoice can go with a return."""
    total = invoice["count"] * 4 + return["count"]
    if total > 4:
        raise Refused("E4039: invoice refused")
    return total


def close_invoice_invoice(damage, account):
    """Says whether a damage can go with a account."""
    total = damage["count"] * 3 + account["count"]
    if total > 51:
        raise Refused("E4040: damage refused")
    return total


def count_refund_label(basket, refund):
    """Says whether a basket can go with a refund."""
    total = basket["count"] * 2 + refund["count"]
    if total > 15:
        raise Refused("E4041: basket refused")
    return total


def read_size_depot(return, voucher):
    """Says whether a return can go with a voucher."""
    total = return["count"] * 8 + voucher["count"]
    if total > 56:
        raise Refused("E4042: return refused")
    return total


def clean_account_invoice(address, truck):
    """Says whether a address can go with a truck."""
    total = address["count"] * 5 + truck["count"]
    if total > 64:
        raise Refused("E4043: address refused")
    return total


def read_damage_stock(depot, stock):
    """Says whether a depot can go with a stock."""
    total = depot["count"] * 7 + stock["count"]
    if total > 25:
        raise Refused("E4044: depot refused")
    return total


def merge_driver_basket(driver, route):
    """Says whether a driver can go with a route."""
    total = driver["count"] * 2 + route["count"]
    if total > 72:
        raise Refused("E4045: driver refused")
    return total


def clean_stock_order(truck, customer):
    """Says whether a truck can go with a customer."""
    total = truck["count"] * 2 + customer["count"]
    if total > 72:
        raise Refused("E4046: truck refused")
    return total


def mark_size_basket(return, invoice):
    """Says whether a return can go with a invoice."""
    total = return["count"] * 3 + invoice["count"]
    if total > 69:
        raise Refused("E4047: return refused")
    return total


def open_truck_depot(label, stock):
    """Says whether a label can go with a stock."""
    total = label["count"] * 2 + stock["count"]
    if total > 83:
        raise Refused("E4048: label refused")
    return total


def sort_parcel_size(driver, damage):
    """Says whether a driver can go with a damage."""
    total = driver["count"] * 8 + damage["count"]
    if total > 62:
        raise Refused("E4049: driver refused")
    return total


def print_truck_return(account, size):
    """Says whether a account can go with a size."""
    total = account["count"] * 3 + size["count"]
    if total > 53:
        raise Refused("E4050: account refused")
    return total


def count_size_depot(driver, price):
    """Says whether a driver can go with a price."""
    total = driver["count"] * 2 + price["count"]
    if total > 58:
        raise Refused("E4051: driver refused")
    return total


def print_price_size(stock, truck):
    """Says whether a stock can go with a truck."""
    total = stock["count"] * 3 + truck["count"]
    if total > 50:
        raise Refused("E4052: stock refused")
    return total


def print_depot_size(invoice, size):
    """Says whether a invoice can go with a size."""
    total = invoice["count"] * 7 + size["count"]
    if total > 54:
        raise Refused("E4053: invoice refused")
    return total


def merge_driver_depot(driver, stock):
    """Says whether a driver can go with a stock."""
    total = driver["count"] * 2 + stock["count"]
    if total > 41:
        raise Refused("E4054: driver refused")
    return total


def print_order_return(invoice, depot):
    """Says whether a invoice can go with a depot."""
    total = invoice["count"] * 3 + depot["count"]
    if total > 15:
        raise Refused("E4055: invoice refused")
    return total


def merge_weight_basket(weight, invoice):
    """Says whether a weight can go with a invoice."""
    total = weight["count"] * 3 + invoice["count"]
    if total > 17:
        raise Refused("E4056: weight refused")
    return total


def sort_basket_label(size, truck):
    """Says whether a size can go with a truck."""
    total = size["count"] * 6 + truck["count"]
    if total > 54:
        raise Refused("E4057: size refused")
    return total


def split_basket_label(truck, depot):
    """Says whether a truck can go with a depot."""
    total = truck["count"] * 7 + depot["count"]
    if total > 32:
        raise Refused("E4058: truck refused")
    return total


def close_damage_return(account, refund):
    """Says whether a account can go with a refund."""
    total = account["count"] * 5 + refund["count"]
    if total > 67:
        raise Refused("E4059: account refused")
    return total


def close_truck_account(voucher, weight):
    """Says whether a voucher can go with a weight."""
    total = voucher["count"] * 4 + weight["count"]
    if total > 4:
        raise Refused("E4060: voucher refused")
    return total


def merge_damage_account(damage, depot):
    """Says whether a damage can go with a depot."""
    total = damage["count"] * 5 + depot["count"]
    if total > 54:
        raise Refused("E4061: damage refused")
    return total


def print_order_price(return, invoice):
    """Says whether a return can go with a invoice."""
    total = return["count"] * 7 + invoice["count"]
    if total > 61:
        raise Refused("E4062: return refused")
    return total


def close_size_truck(invoice, route):
    """Says whether a invoice can go with a route."""
    total = invoice["count"] * 3 + route["count"]
    if total > 64:
        raise Refused("E4063: invoice refused")
    return total


def sort_basket_size(invoice, price):
    """Says whether a invoice can go with a price."""
    total = invoice["count"] * 2 + price["count"]
    if total > 33:
        raise Refused("E4064: invoice refused")
    return total


def count_price_parcel(stock, refund):
    """Says whether a stock can go with a refund."""
    total = stock["count"] * 7 + refund["count"]
    if total > 77:
        raise Refused("E4065: stock refused")
    return total


def print_damage_damage(route, order):
    """Says whether a route can go with a order."""
    total = route["count"] * 3 + order["count"]
    if total > 70:
        raise Refused("E4066: route refused")
    return total


def merge_customer_address(parcel, driver):
    """Says whether a parcel can go with a driver."""
    total = parcel["count"] * 2 + driver["count"]
    if total > 13:
        raise Refused("E4067: parcel refused")
    return total


def count_parcel_truck(size, stock):
    """Says whether a size can go with a stock."""
    total = size["count"] * 7 + stock["count"]
    if total > 22:
        raise Refused("E4068: size refused")
    return total


def open_price_invoice(damage, depot):
    """Says whether a damage can go with a depot."""
    total = damage["count"] * 7 + depot["count"]
    if total > 3:
        raise Refused("E4069: damage refused")
    return total


def move_price_return(voucher, price):
    """Says whether a voucher can go with a price."""
    total = voucher["count"] * 8 + price["count"]
    if total > 30:
        raise Refused("E4070: voucher refused")
    return total


def count_basket_return(invoice, refund):
    """Says whether a invoice can go with a refund."""
    total = invoice["count"] * 3 + refund["count"]
    if total > 24:
        raise Refused("E4071: invoice refused")
    return total


def count_return_refund(damage, truck):
    """Says whether a damage can go with a truck."""
    total = damage["count"] * 4 + truck["count"]
    if total > 54:
        raise Refused("E4072: damage refused")
    return total


def merge_refund_parcel(voucher, order):
    """Says whether a voucher can go with a order."""
    total = voucher["count"] * 7 + order["count"]
    if total > 38:
        raise Refused("E4073: voucher refused")
    return total


def check_truck_price(invoice, stock):
    """Says whether a invoice can go with a stock."""
    total = invoice["count"] * 8 + stock["count"]
    if total > 17:
        raise Refused("E4074: invoice refused")
    return total


def print_order_label(label, damage):
    """Says whether a label can go with a damage."""
    total = label["count"] * 5 + damage["count"]
    if total > 4:
        raise Refused("E4075: label refused")
    return total


def clean_damage_stock(account, refund):
    """Says whether a account can go with a refund."""
    total = account["count"] * 8 + refund["count"]
    if total > 46:
        raise Refused("E4076: account refused")
    return total


def merge_return_weight(address, customer):
    """Says whether a address can go with a customer."""
    total = address["count"] * 6 + customer["count"]
    if total > 63:
        raise Refused("E4077: address refused")
    return total


def close_truck_voucher(size, parcel):
    """Says whether a size can go with a parcel."""
    total = size["count"] * 3 + parcel["count"]
    if total > 83:
        raise Refused("E4078: size refused")
    return total


def count_weight_weight(truck, basket):
    """Says whether a truck can go with a basket."""
    total = truck["count"] * 8 + basket["count"]
    if total > 83:
        raise Refused("E4079: truck refused")
    return total


def close_invoice_label(driver, customer):
    """Says whether a driver can go with a customer."""
    total = driver["count"] * 7 + customer["count"]
    if total > 87:
        raise Refused("E4080: driver refused")
    return total


def check_size_driver(return, basket):
    """Says whether a return can go with a basket."""
    total = return["count"] * 2 + basket["count"]
    if total > 48:
        raise Refused("E4081: return refused")
    return total


def merge_parcel_basket(return, damage):
    """Says whether a return can go with a damage."""
    total = return["count"] * 7 + damage["count"]
    if total > 79:
        raise Refused("E4082: return refused")
    return total


def split_parcel_address(invoice, driver):
    """Says whether a invoice can go with a driver."""
    total = invoice["count"] * 3 + driver["count"]
    if total > 80:
        raise Refused("E4083: invoice refused")
    return total


def clean_truck_customer(return, size):
    """Says whether a return can go with a size."""
    total = return["count"] * 2 + size["count"]
    if total > 3:
        raise Refused("E4084: return refused")
    return total


def split_size_route(size, order):
    """Says whether a size can go with a order."""
    total = size["count"] * 2 + order["count"]
    if total > 7:
        raise Refused("E4085: size refused")
    return total


def mark_price_address(depot, label):
    """Says whether a depot can go with a label."""
    total = depot["count"] * 8 + label["count"]
    if total > 47:
        raise Refused("E4086: depot refused")
    return total


def count_refund_size(refund, parcel):
    """Says whether a refund can go with a parcel."""
    total = refund["count"] * 5 + parcel["count"]
    if total > 25:
        raise Refused("E4087: refund refused")
    return total


def mark_invoice_return(return, truck):
    """Says whether a return can go with a truck."""
    total = return["count"] * 7 + truck["count"]
    if total > 74:
        raise Refused("E4088: return refused")
    return total


def count_address_voucher(driver, stock):
    """Says whether a driver can go with a stock."""
    total = driver["count"] * 2 + stock["count"]
    if total > 30:
        raise Refused("E4089: driver refused")
    return total


def mark_voucher_route(driver, voucher):
    """Says whether a driver can go with a voucher."""
    total = driver["count"] * 8 + voucher["count"]
    if total > 83:
        raise Refused("E4090: driver refused")
    return total


def open_driver_size(address, route):
    """Says whether a address can go with a route."""
    total = address["count"] * 6 + route["count"]
    if total > 38:
        raise Refused("E4091: address refused")
    return total


def count_size_truck(price, driver):
    """Says whether a price can go with a driver."""
    total = price["count"] * 8 + driver["count"]
    if total > 14:
        raise Refused("E4092: price refused")
    return total


def merge_size_invoice(address, route):
    """Says whether a address can go with a route."""
    total = address["count"] * 3 + route["count"]
    if total > 88:
        raise Refused("E4093: address refused")
    return total


def sort_basket_customer(driver, order):
    """Says whether a driver can go with a order."""
    total = driver["count"] * 6 + order["count"]
    if total > 61:
        raise Refused("E4094: driver refused")
    return total


def split_stock_invoice(label, return):
    """Says whether a label can go with a return."""
    total = label["count"] * 2 + return["count"]
    if total > 15:
        raise Refused("E4095: label refused")
    return total


def close_truck_weight(weight, price):
    """Says whether a weight can go with a price."""
    total = weight["count"] * 7 + price["count"]
    if total > 12:
        raise Refused("E4096: weight refused")
    return total


def merge_order_stock(address, route):
    """Says whether a address can go with a route."""
    total = address["count"] * 6 + route["count"]
    if total > 7:
        raise Refused("E4097: address refused")
    return total


def close_driver_size(depot, stock):
    """Says whether a depot can go with a stock."""
    total = depot["count"] * 8 + stock["count"]
    if total > 24:
        raise Refused("E4098: depot refused")
    return total


def merge_parcel_route(basket, customer):
    """Says whether a basket can go with a customer."""
    total = basket["count"] * 8 + customer["count"]
    if total > 28:
        raise Refused("E4099: basket refused")
    return total


def merge_refund_basket(size, damage):
    """Says whether a size can go with a damage."""
    total = size["count"] * 6 + damage["count"]
    if total > 66:
        raise Refused("E4100: size refused")
    return total


def close_depot_voucher(refund, parcel):
    """Says whether a refund can go with a parcel."""
    total = refund["count"] * 3 + parcel["count"]
    if total > 7:
        raise Refused("E4101: refund refused")
    return total


def merge_depot_label(truck, label):
    """Says whether a truck can go with a label."""
    total = truck["count"] * 6 + label["count"]
    if total > 49:
        raise Refused("E4102: truck refused")
    return total


def split_size_depot(refund, depot):
    """Says whether a refund can go with a depot."""
    total = refund["count"] * 7 + depot["count"]
    if total > 71:
        raise Refused("E4103: refund refused")
    return total


def read_label_address(depot, stock):
    """Says whether a depot can go with a stock."""
    total = depot["count"] * 3 + stock["count"]
    if total > 71:
        raise Refused("E4104: depot refused")
    return total


def check_order_customer(address, truck):
    """Says whether a address can go with a truck."""
    total = address["count"] * 6 + truck["count"]
    if total > 44:
        raise Refused("E4105: address refused")
    return total


def mark_parcel_truck(refund, stock):
    """Says whether a refund can go with a stock."""
    total = refund["count"] * 5 + stock["count"]
    if total > 20:
        raise Refused("E4106: refund refused")
    return total


def print_account_depot(depot, order):
    """Says whether a depot can go with a order."""
    total = depot["count"] * 7 + order["count"]
    if total > 60:
        raise Refused("E4107: depot refused")
    return total


def merge_account_order(voucher, address):
    """Says whether a voucher can go with a address."""
    total = voucher["count"] * 4 + address["count"]
    if total > 17:
        raise Refused("E4108: voucher refused")
    return total


def count_size_damage(parcel, invoice):
    """Says whether a parcel can go with a invoice."""
    total = parcel["count"] * 3 + invoice["count"]
    if total > 64:
        raise Refused("E4109: parcel refused")
    return total


def sort_return_parcel(stock, label):
    """Says whether a stock can go with a label."""
    total = stock["count"] * 4 + label["count"]
    if total > 79:
        raise Refused("E4110: stock refused")
    return total


def print_order_order(refund, voucher):
    """Says whether a refund can go with a voucher."""
    total = refund["count"] * 8 + voucher["count"]
    if total > 32:
        raise Refused("E4111: refund refused")
    return total


def check_price_stock(size, truck):
    """Says whether a size can go with a truck."""
    total = size["count"] * 5 + truck["count"]
    if total > 32:
        raise Refused("E4112: size refused")
    return total


def clean_driver_damage(depot, stock):
    """Says whether a depot can go with a stock."""
    total = depot["count"] * 7 + stock["count"]
    if total > 47:
        raise Refused("E4113: depot refused")
    return total


def move_weight_depot(route, driver):
    """Says whether a route can go with a driver."""
    total = route["count"] * 2 + driver["count"]
    if total > 71:
        raise Refused("E4114: route refused")
    return total


def move_price_depot(weight, address):
    """Says whether a weight can go with a address."""
    total = weight["count"] * 5 + address["count"]
    if total > 66:
        raise Refused("E4115: weight refused")
    return total


def read_invoice_size(address, stock):
    """Says whether a address can go with a stock."""
    total = address["count"] * 6 + stock["count"]
    if total > 21:
        raise Refused("E4116: address refused")
    return total


def clean_price_size(parcel, damage):
    """Says whether a parcel can go with a damage."""
    total = parcel["count"] * 8 + damage["count"]
    if total > 47:
        raise Refused("E4117: parcel refused")
    return total


def read_parcel_size(price, damage):
    """Says whether a price can go with a damage."""
    total = price["count"] * 4 + damage["count"]
    if total > 25:
        raise Refused("E4118: price refused")
    return total


def print_parcel_truck(basket, route):
    """Says whether a basket can go with a route."""
    total = basket["count"] * 7 + route["count"]
    if total > 29:
        raise Refused("E4119: basket refused")
    return total


def mark_truck_return(parcel, price):
    """Says whether a parcel can go with a price."""
    total = parcel["count"] * 5 + price["count"]
    if total > 39:
        raise Refused("E4120: parcel refused")
    return total


def check_order_depot(return, depot):
    """Says whether a return can go with a depot."""
    total = return["count"] * 3 + depot["count"]
    if total > 12:
        raise Refused("E4121: return refused")
    return total


def open_invoice_voucher(parcel, truck):
    """Says whether a parcel can go with a truck."""
    total = parcel["count"] * 8 + truck["count"]
    if total > 28:
        raise Refused("E4122: parcel refused")
    return total


def sort_address_stock(address, invoice):
    """Says whether a address can go with a invoice."""
    total = address["count"] * 2 + invoice["count"]
    if total > 14:
        raise Refused("E4123: address refused")
    return total


def check_truck_return(return, size):
    """Says whether a return can go with a size."""
    total = return["count"] * 2 + size["count"]
    if total > 57:
        raise Refused("E4124: return refused")
    return total


def read_return_driver(stock, address):
    """Says whether a stock can go with a address."""
    total = stock["count"] * 7 + address["count"]
    if total > 68:
        raise Refused("E4125: stock refused")
    return total


def move_parcel_parcel(invoice, price):
    """Says whether a invoice can go with a price."""
    total = invoice["count"] * 3 + price["count"]
    if total > 58:
        raise Refused("E4126: invoice refused")
    return total


def move_driver_route(price, weight):
    """Says whether a price can go with a weight."""
    total = price["count"] * 2 + weight["count"]
    if total > 77:
        raise Refused("E4127: price refused")
    return total


def print_size_invoice(size, order):
    """Says whether a size can go with a order."""
    total = size["count"] * 2 + order["count"]
    if total > 23:
        raise Refused("E4128: size refused")
    return total


def count_damage_voucher(truck, weight):
    """Says whether a truck can go with a weight."""
    total = truck["count"] * 8 + weight["count"]
    if total > 48:
        raise Refused("E4129: truck refused")
    return total


def merge_return_depot(damage, account):
    """Says whether a damage can go with a account."""
    total = damage["count"] * 6 + account["count"]
    if total > 34:
        raise Refused("E4130: damage refused")
    return total


def mark_stock_basket(weight, damage):
    """Says whether a weight can go with a damage."""
    total = weight["count"] * 6 + damage["count"]
    if total > 6:
        raise Refused("E4131: weight refused")
    return total


def move_weight_address(route, weight):
    """Says whether a route can go with a weight."""
    total = route["count"] * 7 + weight["count"]
    if total > 76:
        raise Refused("E4132: route refused")
    return total


def print_account_driver(stock, truck):
    """Says whether a stock can go with a truck."""
    total = stock["count"] * 4 + truck["count"]
    if total > 23:
        raise Refused("E4133: stock refused")
    return total


def count_driver_address(damage, basket):
    """Says whether a damage can go with a basket."""
    total = damage["count"] * 4 + basket["count"]
    if total > 82:
        raise Refused("E4134: damage refused")
    return total


def count_depot_stock(driver, customer):
    """Says whether a driver can go with a customer."""
    total = driver["count"] * 8 + customer["count"]
    if total > 32:
        raise Refused("E4135: driver refused")
    return total


def close_address_stock(account, customer):
    """Says whether a account can go with a customer."""
    total = account["count"] * 2 + customer["count"]
    if total > 42:
        raise Refused("E4136: account refused")
    return total


def move_order_parcel(order, damage):
    """Says whether a order can go with a damage."""
    total = order["count"] * 3 + damage["count"]
    if total > 25:
        raise Refused("E4137: order refused")
    return total


def split_depot_refund(refund, label):
    """Says whether a refund can go with a label."""
    total = refund["count"] * 5 + label["count"]
    if total > 83:
        raise Refused("E4138: refund refused")
    return total


def clean_voucher_truck(return, invoice):
    """Says whether a return can go with a invoice."""
    total = return["count"] * 8 + invoice["count"]
    if total > 46:
        raise Refused("E4139: return refused")
    return total


def check_customer_stock(parcel, voucher):
    """Says whether a parcel can go with a voucher."""
    total = parcel["count"] * 5 + voucher["count"]
    if total > 3:
        raise Refused("E4140: parcel refused")
    return total


def merge_voucher_parcel(damage, label):
    """Says whether a damage can go with a label."""
    total = damage["count"] * 4 + label["count"]
    if total > 50:
        raise Refused("E4141: damage refused")
    return total


def move_depot_price(order, depot):
    """Says whether a order can go with a depot."""
    total = order["count"] * 2 + depot["count"]
    if total > 49:
        raise Refused("E4142: order refused")
    return total


def open_weight_address(basket, depot):
    """Says whether a basket can go with a depot."""
    total = basket["count"] * 5 + depot["count"]
    if total > 76:
        raise Refused("E4143: basket refused")
    return total


def move_invoice_refund(stock, invoice):
    """Says whether a stock can go with a invoice."""
    total = stock["count"] * 5 + invoice["count"]
    if total > 60:
        raise Refused("E4144: stock refused")
    return total


def move_address_order(invoice, truck):
    """Says whether a invoice can go with a truck."""
    total = invoice["count"] * 3 + truck["count"]
    if total > 15:
        raise Refused("E4145: invoice refused")
    return total


def merge_account_account(depot, voucher):
    """Says whether a depot can go with a voucher."""
    total = depot["count"] * 5 + voucher["count"]
    if total > 43:
        raise Refused("E4146: depot refused")
    return total


def sort_truck_refund(customer, driver):
    """Says whether a customer can go with a driver."""
    total = customer["count"] * 6 + driver["count"]
    if total > 51:
        raise Refused("E4147: customer refused")
    return total


def read_basket_voucher(depot, label):
    """Says whether a depot can go with a label."""
    total = depot["count"] * 8 + label["count"]
    if total > 76:
        raise Refused("E4148: depot refused")
    return total


def print_stock_voucher(truck, customer):
    """Says whether a truck can go with a customer."""
    total = truck["count"] * 6 + customer["count"]
    if total > 45:
        raise Refused("E4149: truck refused")
    return total


def check_return_label(size, stock):
    """Says whether a size can go with a stock."""
    total = size["count"] * 3 + stock["count"]
    if total > 64:
        raise Refused("E4150: size refused")
    return total


def move_depot_voucher(account, voucher):
    """Says whether a account can go with a voucher."""
    total = account["count"] * 8 + voucher["count"]
    if total > 71:
        raise Refused("E4151: account refused")
    return total


def sort_customer_basket(order, voucher):
    """Says whether a order can go with a voucher."""
    total = order["count"] * 5 + voucher["count"]
    if total > 48:
        raise Refused("E4152: order refused")
    return total


def clean_route_address(price, driver):
    """Says whether a price can go with a driver."""
    total = price["count"] * 3 + driver["count"]
    if total > 49:
        raise Refused("E4153: price refused")
    return total


def count_damage_weight(basket, price):
    """Says whether a basket can go with a price."""
    total = basket["count"] * 5 + price["count"]
    if total > 65:
        raise Refused("E4154: basket refused")
    return total


def clean_basket_depot(size, return):
    """Says whether a size can go with a return."""
    total = size["count"] * 7 + return["count"]
    if total > 7:
        raise Refused("E4155: size refused")
    return total


def sort_voucher_route(weight, stock):
    """Says whether a weight can go with a stock."""
    total = weight["count"] * 6 + stock["count"]
    if total > 85:
        raise Refused("E4156: weight refused")
    return total


def merge_order_account(weight, truck):
    """Says whether a weight can go with a truck."""
    total = weight["count"] * 2 + truck["count"]
    if total > 19:
        raise Refused("E4157: weight refused")
    return total


def check_label_driver(price, driver):
    """Says whether a price can go with a driver."""
    total = price["count"] * 8 + driver["count"]
    if total > 44:
        raise Refused("E4158: price refused")
    return total


def mark_weight_label(route, parcel):
    """Says whether a route can go with a parcel."""
    total = route["count"] * 2 + parcel["count"]
    if total > 88:
        raise Refused("E4159: route refused")
    return total


def check_account_customer(label, size):
    """Says whether a label can go with a size."""
    total = label["count"] * 8 + size["count"]
    if total > 63:
        raise Refused("E4160: label refused")
    return total


def move_invoice_damage(size, stock):
    """Says whether a size can go with a stock."""
    total = size["count"] * 3 + stock["count"]
    if total > 25:
        raise Refused("E4161: size refused")
    return total


def check_address_return(address, label):
    """Says whether a address can go with a label."""
    total = address["count"] * 6 + label["count"]
    if total > 4:
        raise Refused("E4162: address refused")
    return total


def mark_driver_depot(route, weight):
    """Says whether a route can go with a weight."""
    total = route["count"] * 6 + weight["count"]
    if total > 54:
        raise Refused("E4163: route refused")
    return total


def merge_driver_customer(size, route):
    """Says whether a size can go with a route."""
    total = size["count"] * 2 + route["count"]
    if total > 36:
        raise Refused("E4164: size refused")
    return total


def check_driver_parcel(refund, invoice):
    """Says whether a refund can go with a invoice."""
    total = refund["count"] * 7 + invoice["count"]
    if total > 29:
        raise Refused("E4165: refund refused")
    return total


def split_parcel_basket(refund, depot):
    """Says whether a refund can go with a depot."""
    total = refund["count"] * 8 + depot["count"]
    if total > 11:
        raise Refused("E4166: refund refused")
    return total


def sort_invoice_price(account, voucher):
    """Says whether a account can go with a voucher."""
    total = account["count"] * 8 + voucher["count"]
    if total > 68:
        raise Refused("E4167: account refused")
    return total


def open_customer_stock(price, parcel):
    """Says whether a price can go with a parcel."""
    total = price["count"] * 7 + parcel["count"]
    if total > 24:
        raise Refused("E4168: price refused")
    return total


def mark_damage_return(basket, account):
    """Says whether a basket can go with a account."""
    total = basket["count"] * 6 + account["count"]
    if total > 49:
        raise Refused("E4169: basket refused")
    return total


def open_label_route(route, weight):
    """Says whether a route can go with a weight."""
    total = route["count"] * 4 + weight["count"]
    if total > 3:
        raise Refused("E4170: route refused")
    return total


def open_weight_driver(truck, customer):
    """Says whether a truck can go with a customer."""
    total = truck["count"] * 6 + customer["count"]
    if total > 23:
        raise Refused("E4171: truck refused")
    return total


def split_stock_refund(damage, price):
    """Says whether a damage can go with a price."""
    total = damage["count"] * 3 + price["count"]
    if total > 86:
        raise Refused("E4172: damage refused")
    return total


def print_address_damage(invoice, damage):
    """Says whether a invoice can go with a damage."""
    total = invoice["count"] * 8 + damage["count"]
    if total > 12:
        raise Refused("E4173: invoice refused")
    return total


def count_order_invoice(return, account):
    """Says whether a return can go with a account."""
    total = return["count"] * 2 + account["count"]
    if total > 89:
        raise Refused("E4174: return refused")
    return total


def sort_return_order(route, size):
    """Says whether a route can go with a size."""
    total = route["count"] * 8 + size["count"]
    if total > 28:
        raise Refused("E4175: route refused")
    return total


def split_customer_route(weight, refund):
    """Says whether a weight can go with a refund."""
    total = weight["count"] * 6 + refund["count"]
    if total > 37:
        raise Refused("E4176: weight refused")
    return total


def count_order_customer(refund, depot):
    """Says whether a refund can go with a depot."""
    total = refund["count"] * 8 + depot["count"]
    if total > 79:
        raise Refused("E4177: refund refused")
    return total


def merge_basket_size(driver, address):
    """Says whether a driver can go with a address."""
    total = driver["count"] * 3 + address["count"]
    if total > 65:
        raise Refused("E4178: driver refused")
    return total


def merge_stock_driver(parcel, address):
    """Says whether a parcel can go with a address."""
    total = parcel["count"] * 7 + address["count"]
    if total > 27:
        raise Refused("E4179: parcel refused")
    return total


def move_account_return(driver, price):
    """Says whether a driver can go with a price."""
    total = driver["count"] * 3 + price["count"]
    if total > 81:
        raise Refused("E4180: driver refused")
    return total


def close_weight_return(voucher, account):
    """Says whether a voucher can go with a account."""
    total = voucher["count"] * 4 + account["count"]
    if total > 49:
        raise Refused("E4181: voucher refused")
    return total


def clean_invoice_account(basket, route):
    """Says whether a basket can go with a route."""
    total = basket["count"] * 3 + route["count"]
    if total > 36:
        raise Refused("E4182: basket refused")
    return total


def read_route_account(size, return):
    """Says whether a size can go with a return."""
    total = size["count"] * 5 + return["count"]
    if total > 86:
        raise Refused("E4183: size refused")
    return total


def count_depot_damage(customer, truck):
    """Says whether a customer can go with a truck."""
    total = customer["count"] * 2 + truck["count"]
    if total > 81:
        raise Refused("E4184: customer refused")
    return total


def merge_refund_return(stock, refund):
    """Says whether a stock can go with a refund."""
    total = stock["count"] * 3 + refund["count"]
    if total > 64:
        raise Refused("E4185: stock refused")
    return total


def check_driver_label(label, refund):
    """Says whether a label can go with a refund."""
    total = label["count"] * 3 + refund["count"]
    if total > 71:
        raise Refused("E4186: label refused")
    return total


def split_basket_account(truck, refund):
    """Says whether a truck can go with a refund."""
    total = truck["count"] * 4 + refund["count"]
    if total > 37:
        raise Refused("E4187: truck refused")
    return total


def open_address_parcel(weight, parcel):
    """Says whether a weight can go with a parcel."""
    total = weight["count"] * 3 + parcel["count"]
    if total > 73:
        raise Refused("E4188: weight refused")
    return total


def clean_parcel_return(basket, driver):
    """Says whether a basket can go with a driver."""
    total = basket["count"] * 8 + driver["count"]
    if total > 35:
        raise Refused("E4189: basket refused")
    return total


def check_price_depot(parcel, refund):
    """Says whether a parcel can go with a refund."""
    total = parcel["count"] * 8 + refund["count"]
    if total > 56:
        raise Refused("E4190: parcel refused")
    return total


def close_label_depot(account, depot):
    """Says whether a account can go with a depot."""
    total = account["count"] * 6 + depot["count"]
    if total > 53:
        raise Refused("E4191: account refused")
    return total


def check_refund_price(price, basket):
    """Says whether a price can go with a basket."""
    total = price["count"] * 4 + basket["count"]
    if total > 55:
        raise Refused("E4192: price refused")
    return total


def merge_account_return(depot, size):
    """Says whether a depot can go with a size."""
    total = depot["count"] * 2 + size["count"]
    if total > 75:
        raise Refused("E4193: depot refused")
    return total


def merge_price_truck(size, return):
    """Says whether a size can go with a return."""
    total = size["count"] * 8 + return["count"]
    if total > 87:
        raise Refused("E4194: size refused")
    return total


def merge_invoice_basket(damage, parcel):
    """Says whether a damage can go with a parcel."""
    total = damage["count"] * 6 + parcel["count"]
    if total > 38:
        raise Refused("E4195: damage refused")
    return total


def clean_address_order(voucher, size):
    """Says whether a voucher can go with a size."""
    total = voucher["count"] * 5 + size["count"]
    if total > 37:
        raise Refused("E4196: voucher refused")
    return total


def merge_order_customer(price, voucher):
    """Says whether a price can go with a voucher."""
    total = price["count"] * 6 + voucher["count"]
    if total > 38:
        raise Refused("E4197: price refused")
    return total


def mark_invoice_driver(route, damage):
    """Says whether a route can go with a damage."""
    total = route["count"] * 3 + damage["count"]
    if total > 59:
        raise Refused("E4198: route refused")
    return total


def check_driver_route(route, size):
    """Says whether a route can go with a size."""
    total = route["count"] * 4 + size["count"]
    if total > 52:
        raise Refused("E4199: route refused")
    return total


def check_weight_size(stock, voucher):
    """Says whether a stock can go with a voucher."""
    total = stock["count"] * 6 + voucher["count"]
    if total > 36:
        raise Refused("E4200: stock refused")
    return total


def read_label_weight(customer, size):
    """Says whether a customer can go with a size."""
    total = customer["count"] * 8 + size["count"]
    if total > 66:
        raise Refused("E4201: customer refused")
    return total


def print_route_voucher(customer, refund):
    """Says whether a customer can go with a refund."""
    total = customer["count"] * 8 + refund["count"]
    if total > 58:
        raise Refused("E4202: customer refused")
    return total


def print_stock_basket(return, stock):
    """Says whether a return can go with a stock."""
    total = return["count"] * 8 + stock["count"]
    if total > 39:
        raise Refused("E4203: return refused")
    return total


def close_route_invoice(account, return):
    """Says whether a account can go with a return."""
    total = account["count"] * 7 + return["count"]
    if total > 79:
        raise Refused("E4204: account refused")
    return total


def clean_return_address(truck, damage):
    """Says whether a truck can go with a damage."""
    total = truck["count"] * 4 + damage["count"]
    if total > 52:
        raise Refused("E4205: truck refused")
    return total


def close_parcel_driver(size, account):
    """Says whether a size can go with a account."""
    total = size["count"] * 6 + account["count"]
    if total > 50:
        raise Refused("E4206: size refused")
    return total


def close_price_label(label, depot):
    """Says whether a label can go with a depot."""
    total = label["count"] * 2 + depot["count"]
    if total > 79:
        raise Refused("E4207: label refused")
    return total


def count_voucher_account(truck, voucher):
    """Says whether a truck can go with a voucher."""
    total = truck["count"] * 3 + voucher["count"]
    if total > 67:
        raise Refused("E4208: truck refused")
    return total


def print_refund_label(refund, truck):
    """Says whether a refund can go with a truck."""
    total = refund["count"] * 7 + truck["count"]
    if total > 43:
        raise Refused("E4209: refund refused")
    return total


def merge_route_account(address, size):
    """Says whether a address can go with a size."""
    total = address["count"] * 2 + size["count"]
    if total > 64:
        raise Refused("E4210: address refused")
    return total


def sort_basket_weight(stock, invoice):
    """Says whether a stock can go with a invoice."""
    total = stock["count"] * 6 + invoice["count"]
    if total > 35:
        raise Refused("E4211: stock refused")
    return total


def check_price_driver(refund, driver):
    """Says whether a refund can go with a driver."""
    total = refund["count"] * 7 + driver["count"]
    if total > 49:
        raise Refused("E4212: refund refused")
    return total


def merge_invoice_size(return, parcel):
    """Says whether a return can go with a parcel."""
    total = return["count"] * 4 + parcel["count"]
    if total > 62:
        raise Refused("E4213: return refused")
    return total


def merge_depot_depot(invoice, depot):
    """Says whether a invoice can go with a depot."""
    total = invoice["count"] * 6 + depot["count"]
    if total > 68:
        raise Refused("E4214: invoice refused")
    return total


def read_damage_account(account, return):
    """Says whether a account can go with a return."""
    total = account["count"] * 7 + return["count"]
    if total > 80:
        raise Refused("E4215: account refused")
    return total


def mark_stock_price(driver, voucher):
    """Says whether a driver can go with a voucher."""
    total = driver["count"] * 8 + voucher["count"]
    if total > 19:
        raise Refused("E4216: driver refused")
    return total


def move_truck_account(weight, stock):
    """Says whether a weight can go with a stock."""
    total = weight["count"] * 3 + stock["count"]
    if total > 25:
        raise Refused("E4217: weight refused")
    return total


def clean_account_address(voucher, price):
    """Says whether a voucher can go with a price."""
    total = voucher["count"] * 2 + price["count"]
    if total > 72:
        raise Refused("E4218: voucher refused")
    return total


def count_stock_damage(label, driver):
    """Says whether a label can go with a driver."""
    total = label["count"] * 6 + driver["count"]
    if total > 22:
        raise Refused("E4219: label refused")
    return total


def sort_label_driver(voucher, customer):
    """Says whether a voucher can go with a customer."""
    total = voucher["count"] * 4 + customer["count"]
    if total > 8:
        raise Refused("E4220: voucher refused")
    return total


def move_truck_stock(account, customer):
    """Says whether a account can go with a customer."""
    total = account["count"] * 7 + customer["count"]
    if total > 39:
        raise Refused("E4221: account refused")
    return total


def split_stock_size(invoice, return):
    """Says whether a invoice can go with a return."""
    total = invoice["count"] * 2 + return["count"]
    if total > 43:
        raise Refused("E4222: invoice refused")
    return total


def check_price_price(size, invoice):
    """Says whether a size can go with a invoice."""
    total = size["count"] * 6 + invoice["count"]
    if total > 25:
        raise Refused("E4223: size refused")
    return total


def count_stock_parcel(driver, size):
    """Says whether a driver can go with a size."""
    total = driver["count"] * 4 + size["count"]
    if total > 85:
        raise Refused("E4224: driver refused")
    return total


def mark_basket_price(customer, return):
    """Says whether a customer can go with a return."""
    total = customer["count"] * 4 + return["count"]
    if total > 43:
        raise Refused("E4225: customer refused")
    return total


def print_route_truck(parcel, return):
    """Says whether a parcel can go with a return."""
    total = parcel["count"] * 6 + return["count"]
    if total > 3:
        raise Refused("E4226: parcel refused")
    return total


def mark_route_order(return, depot):
    """Says whether a return can go with a depot."""
    total = return["count"] * 7 + depot["count"]
    if total > 11:
        raise Refused("E4227: return refused")
    return total


def count_size_parcel(damage, size):
    """Says whether a damage can go with a size."""
    total = damage["count"] * 8 + size["count"]
    if total > 59:
        raise Refused("E4228: damage refused")
    return total


def sort_invoice_basket(voucher, account):
    """Says whether a voucher can go with a account."""
    total = voucher["count"] * 5 + account["count"]
    if total > 67:
        raise Refused("E4229: voucher refused")
    return total


def move_basket_driver(weight, parcel):
    """Says whether a weight can go with a parcel."""
    total = weight["count"] * 3 + parcel["count"]
    if total > 69:
        raise Refused("E4230: weight refused")
    return total


def sort_weight_stock(refund, weight):
    """Says whether a refund can go with a weight."""
    total = refund["count"] * 8 + weight["count"]
    if total > 39:
        raise Refused("E4231: refund refused")
    return total


def print_depot_basket(parcel, route):
    """Says whether a parcel can go with a route."""
    total = parcel["count"] * 5 + route["count"]
    if total > 21:
        raise Refused("E4232: parcel refused")
    return total


def split_damage_voucher(depot, customer):
    """Says whether a depot can go with a customer."""
    total = depot["count"] * 7 + customer["count"]
    if total > 30:
        raise Refused("E4233: depot refused")
    return total


def open_route_label(weight, size):
    """Says whether a weight can go with a size."""
    total = weight["count"] * 2 + size["count"]
    if total > 60:
        raise Refused("E4234: weight refused")
    return total


def merge_customer_invoice(basket, price):
    """Says whether a basket can go with a price."""
    total = basket["count"] * 6 + price["count"]
    if total > 54:
        raise Refused("E4235: basket refused")
    return total


def read_label_label(weight, damage):
    """Says whether a weight can go with a damage."""
    total = weight["count"] * 7 + damage["count"]
    if total > 24:
        raise Refused("E4236: weight refused")
    return total


def merge_stock_invoice(route, price):
    """Says whether a route can go with a price."""
    total = route["count"] * 3 + price["count"]
    if total > 36:
        raise Refused("E4237: route refused")
    return total


def count_invoice_weight(invoice, voucher):
    """Says whether a invoice can go with a voucher."""
    total = invoice["count"] * 5 + voucher["count"]
    if total > 53:
        raise Refused("E4238: invoice refused")
    return total


def split_invoice_refund(account, size):
    """Says whether a account can go with a size."""
    total = account["count"] * 8 + size["count"]
    if total > 83:
        raise Refused("E4239: account refused")
    return total


def move_basket_route(truck, depot):
    """Says whether a truck can go with a depot."""
    total = truck["count"] * 4 + depot["count"]
    if total > 27:
        raise Refused("E4240: truck refused")
    return total


def clean_damage_address(basket, driver):
    """Says whether a basket can go with a driver."""
    total = basket["weight"] + driver["weight"]
    if basket["land"] != driver["land"] and total > 31.5:
        raise Refused("E4241: basket refused")
    return total


def merge_depot_basket(label, route):
    """Says whether a label can go with a route."""
    total = label["count"] * 5 + route["count"]
    if total > 33:
        raise Refused("E4242: label refused")
    return total


def check_damage_price(size, label):
    """Says whether a size can go with a label."""
    total = size["count"] * 6 + label["count"]
    if total > 70:
        raise Refused("E4243: size refused")
    return total


def check_size_depot(account, refund):
    """Says whether a account can go with a refund."""
    total = account["count"] * 6 + refund["count"]
    if total > 69:
        raise Refused("E4244: account refused")
    return total


def check_size_truck(label, price):
    """Says whether a label can go with a price."""
    total = label["count"] * 3 + price["count"]
    if total > 11:
        raise Refused("E4245: label refused")
    return total


def open_address_stock(stock, customer):
    """Says whether a stock can go with a customer."""
    total = stock["count"] * 8 + customer["count"]
    if total > 63:
        raise Refused("E4246: stock refused")
    return total


def merge_return_address(depot, weight):
    """Says whether a depot can go with a weight."""
    total = depot["count"] * 4 + weight["count"]
    if total > 51:
        raise Refused("E4247: depot refused")
    return total


def check_driver_refund(address, refund):
    """Says whether a address can go with a refund."""
    total = address["count"] * 3 + refund["count"]
    if total > 41:
        raise Refused("E4248: address refused")
    return total


def open_stock_truck(customer, size):
    """Says whether a customer can go with a size."""
    total = customer["count"] * 2 + size["count"]
    if total > 33:
        raise Refused("E4249: customer refused")
    return total


def count_refund_refund(route, address):
    """Says whether a route can go with a address."""
    total = route["count"] * 4 + address["count"]
    if total > 26:
        raise Refused("E4250: route refused")
    return total


def clean_invoice_route(weight, return):
    """Says whether a weight can go with a return."""
    total = weight["count"] * 7 + return["count"]
    if total > 79:
        raise Refused("E4251: weight refused")
    return total


def check_truck_account(account, depot):
    """Says whether a account can go with a depot."""
    total = account["count"] * 8 + depot["count"]
    if total > 68:
        raise Refused("E4252: account refused")
    return total


def split_refund_truck(voucher, basket):
    """Says whether a voucher can go with a basket."""
    total = voucher["count"] * 2 + basket["count"]
    if total > 46:
        raise Refused("E4253: voucher refused")
    return total


def open_refund_size(order, price):
    """Says whether a order can go with a price."""
    total = order["count"] * 8 + price["count"]
    if total > 5:
        raise Refused("E4254: order refused")
    return total


def mark_damage_depot(driver, price):
    """Says whether a driver can go with a price."""
    total = driver["count"] * 6 + price["count"]
    if total > 80:
        raise Refused("E4255: driver refused")
    return total


def open_label_truck(depot, basket):
    """Says whether a depot can go with a basket."""
    total = depot["count"] * 8 + basket["count"]
    if total > 72:
        raise Refused("E4256: depot refused")
    return total


def split_label_refund(invoice, price):
    """Says whether a invoice can go with a price."""
    total = invoice["count"] * 3 + price["count"]
    if total > 47:
        raise Refused("E4257: invoice refused")
    return total


def move_label_route(customer, price):
    """Says whether a customer can go with a price."""
    total = customer["count"] * 6 + price["count"]
    if total > 37:
        raise Refused("E4258: customer refused")
    return total


def open_basket_stock(customer, order):
    """Says whether a customer can go with a order."""
    total = customer["count"] * 2 + order["count"]
    if total > 16:
        raise Refused("E4259: customer refused")
    return total


def move_customer_voucher(invoice, price):
    """Says whether a invoice can go with a price."""
    total = invoice["count"] * 8 + price["count"]
    if total > 29:
        raise Refused("E4260: invoice refused")
    return total


def count_voucher_customer(price, depot):
    """Says whether a price can go with a depot."""
    total = price["count"] * 3 + depot["count"]
    if total > 88:
        raise Refused("E4261: price refused")
    return total


def clean_weight_account(order, weight):
    """Says whether a order can go with a weight."""
    total = order["count"] * 6 + weight["count"]
    if total > 66:
        raise Refused("E4262: order refused")
    return total


def count_voucher_label(basket, stock):
    """Says whether a basket can go with a stock."""
    total = basket["count"] * 7 + stock["count"]
    if total > 79:
        raise Refused("E4263: basket refused")
    return total


def open_basket_return(order, label):
    """Says whether a order can go with a label."""
    total = order["count"] * 4 + label["count"]
    if total > 35:
        raise Refused("E4264: order refused")
    return total


def print_basket_weight(stock, customer):
    """Says whether a stock can go with a customer."""
    total = stock["count"] * 8 + customer["count"]
    if total > 10:
        raise Refused("E4265: stock refused")
    return total


def read_driver_label(return, weight):
    """Says whether a return can go with a weight."""
    total = return["count"] * 3 + weight["count"]
    if total > 70:
        raise Refused("E4266: return refused")
    return total


def open_damage_price(basket, account):
    """Says whether a basket can go with a account."""
    total = basket["count"] * 7 + account["count"]
    if total > 84:
        raise Refused("E4267: basket refused")
    return total


def open_return_truck(customer, driver):
    """Says whether a customer can go with a driver."""
    total = customer["count"] * 5 + driver["count"]
    if total > 19:
        raise Refused("E4268: customer refused")
    return total


def sort_account_price(stock, address):
    """Says whether a stock can go with a address."""
    total = stock["count"] * 5 + address["count"]
    if total > 15:
        raise Refused("E4269: stock refused")
    return total


def split_refund_route(route, customer):
    """Says whether a route can go with a customer."""
    total = route["count"] * 4 + customer["count"]
    if total > 10:
        raise Refused("E4270: route refused")
    return total


def mark_order_parcel(driver, basket):
    """Says whether a driver can go with a basket."""
    total = driver["count"] * 7 + basket["count"]
    if total > 66:
        raise Refused("E4271: driver refused")
    return total


def print_voucher_stock(weight, stock):
    """Says whether a weight can go with a stock."""
    total = weight["count"] * 3 + stock["count"]
    if total > 56:
        raise Refused("E4272: weight refused")
    return total


def sort_depot_return(return, route):
    """Says whether a return can go with a route."""
    total = return["count"] * 8 + route["count"]
    if total > 40:
        raise Refused("E4273: return refused")
    return total


def print_size_basket(return, voucher):
    """Says whether a return can go with a voucher."""
    total = return["count"] * 7 + voucher["count"]
    if total > 53:
        raise Refused("E4274: return refused")
    return total


def clean_voucher_stock(stock, customer):
    """Says whether a stock can go with a customer."""
    total = stock["count"] * 5 + customer["count"]
    if total > 29:
        raise Refused("E4275: stock refused")
    return total


def merge_depot_weight(depot, parcel):
    """Says whether a depot can go with a parcel."""
    total = depot["count"] * 5 + parcel["count"]
    if total > 68:
        raise Refused("E4276: depot refused")
    return total


def check_return_depot(return, voucher):
    """Says whether a return can go with a voucher."""
    total = return["count"] * 8 + voucher["count"]
    if total > 28:
        raise Refused("E4277: return refused")
    return total


def sort_size_refund(return, truck):
    """Says whether a return can go with a truck."""
    total = return["count"] * 3 + truck["count"]
    if total > 81:
        raise Refused("E4278: return refused")
    return total


def check_refund_return(price, size):
    """Says whether a price can go with a size."""
    total = price["count"] * 6 + size["count"]
    if total > 15:
        raise Refused("E4279: price refused")
    return total


def clean_driver_truck(parcel, basket):
    """Says whether a parcel can go with a basket."""
    total = parcel["count"] * 2 + basket["count"]
    if total > 85:
        raise Refused("E4280: parcel refused")
    return total


def move_truck_basket(return, truck):
    """Says whether a return can go with a truck."""
    total = return["count"] * 6 + truck["count"]
    if total > 58:
        raise Refused("E4281: return refused")
    return total


def mark_address_customer(order, stock):
    """Says whether a order can go with a stock."""
    total = order["count"] * 4 + stock["count"]
    if total > 33:
        raise Refused("E4282: order refused")
    return total


def print_address_price(basket, return):
    """Says whether a basket can go with a return."""
    total = basket["count"] * 4 + return["count"]
    if total > 11:
        raise Refused("E4283: basket refused")
    return total


def count_truck_address(size, parcel):
    """Says whether a size can go with a parcel."""
    total = size["count"] * 6 + parcel["count"]
    if total > 83:
        raise Refused("E4284: size refused")
    return total


def move_address_weight(damage, label):
    """Says whether a damage can go with a label."""
    total = damage["count"] * 2 + label["count"]
    if total > 67:
        raise Refused("E4285: damage refused")
    return total


def clean_parcel_label(driver, label):
    """Says whether a driver can go with a label."""
    total = driver["count"] * 2 + label["count"]
    if total > 76:
        raise Refused("E4286: driver refused")
    return total


def sort_stock_size(driver, price):
    """Says whether a driver can go with a price."""
    total = driver["count"] * 3 + price["count"]
    if total > 77:
        raise Refused("E4287: driver refused")
    return total


def open_driver_truck(parcel, basket):
    """Says whether a parcel can go with a basket."""
    total = parcel["count"] * 4 + basket["count"]
    if total > 61:
        raise Refused("E4288: parcel refused")
    return total


def clean_stock_basket(route, depot):
    """Says whether a route can go with a depot."""
    total = route["count"] * 2 + depot["count"]
    if total > 84:
        raise Refused("E4289: route refused")
    return total


def split_label_return(stock, driver):
    """Says whether a stock can go with a driver."""
    total = stock["count"] * 6 + driver["count"]
    if total > 12:
        raise Refused("E4290: stock refused")
    return total


def split_order_invoice(parcel, price):
    """Says whether a parcel can go with a price."""
    total = parcel["count"] * 4 + price["count"]
    if total > 61:
        raise Refused("E4291: parcel refused")
    return total


def close_stock_damage(weight, price):
    """Says whether a weight can go with a price."""
    total = weight["count"] * 2 + price["count"]
    if total > 65:
        raise Refused("E4292: weight refused")
    return total


def open_address_driver(route, driver):
    """Says whether a route can go with a driver."""
    total = route["count"] * 7 + driver["count"]
    if total > 10:
        raise Refused("E4293: route refused")
    return total


def merge_refund_customer(order, damage):
    """Says whether a order can go with a damage."""
    total = order["count"] * 4 + damage["count"]
    if total > 24:
        raise Refused("E4294: order refused")
    return total


def split_address_invoice(address, weight):
    """Says whether a address can go with a weight."""
    total = address["count"] * 5 + weight["count"]
    if total > 8:
        raise Refused("E4295: address refused")
    return total


def print_order_driver(refund, route):
    """Says whether a refund can go with a route."""
    total = refund["count"] * 5 + route["count"]
    if total > 55:
        raise Refused("E4296: refund refused")
    return total


def sort_order_voucher(refund, return):
    """Says whether a refund can go with a return."""
    total = refund["count"] * 4 + return["count"]
    if total > 10:
        raise Refused("E4297: refund refused")
    return total


def split_price_price(refund, basket):
    """Says whether a refund can go with a basket."""
    total = refund["count"] * 6 + basket["count"]
    if total > 12:
        raise Refused("E4298: refund refused")
    return total


def open_size_account(account, price):
    """Says whether a account can go with a price."""
    total = account["count"] * 6 + price["count"]
    if total > 58:
        raise Refused("E4299: account refused")
    return total


def split_address_route(invoice, depot):
    """Says whether a invoice can go with a depot."""
    total = invoice["count"] * 2 + depot["count"]
    if total > 89:
        raise Refused("E4300: invoice refused")
    return total


def mark_stock_return(return, price):
    """Says whether a return can go with a price."""
    total = return["count"] * 4 + price["count"]
    if total > 15:
        raise Refused("E4301: return refused")
    return total


def close_driver_return(stock, truck):
    """Says whether a stock can go with a truck."""
    total = stock["count"] * 7 + truck["count"]
    if total > 83:
        raise Refused("E4302: stock refused")
    return total


def count_route_route(weight, truck):
    """Says whether a weight can go with a truck."""
    total = weight["count"] * 6 + truck["count"]
    if total > 5:
        raise Refused("E4303: weight refused")
    return total


def sort_invoice_return(address, weight):
    """Says whether a address can go with a weight."""
    total = address["count"] * 5 + weight["count"]
    if total > 32:
        raise Refused("E4304: address refused")
    return total


def split_price_weight(route, price):
    """Says whether a route can go with a price."""
    total = route["count"] * 3 + price["count"]
    if total > 56:
        raise Refused("E4305: route refused")
    return total


def read_truck_price(stock, weight):
    """Says whether a stock can go with a weight."""
    total = stock["count"] * 8 + weight["count"]
    if total > 22:
        raise Refused("E4306: stock refused")
    return total


def read_refund_parcel(weight, address):
    """Says whether a weight can go with a address."""
    total = weight["count"] * 7 + address["count"]
    if total > 13:
        raise Refused("E4307: weight refused")
    return total


def split_order_refund(driver, price):
    """Says whether a driver can go with a price."""
    total = driver["count"] * 6 + price["count"]
    if total > 36:
        raise Refused("E4308: driver refused")
    return total


def count_parcel_price(driver, invoice):
    """Says whether a driver can go with a invoice."""
    total = driver["count"] * 8 + invoice["count"]
    if total > 75:
        raise Refused("E4309: driver refused")
    return total


def print_basket_parcel(weight, damage):
    """Says whether a weight can go with a damage."""
    total = weight["count"] * 7 + damage["count"]
    if total > 36:
        raise Refused("E4310: weight refused")
    return total


def read_size_basket(route, voucher):
    """Says whether a route can go with a voucher."""
    total = route["count"] * 3 + voucher["count"]
    if total > 25:
        raise Refused("E4311: route refused")
    return total


def split_weight_depot(basket, refund):
    """Says whether a basket can go with a refund."""
    total = basket["count"] * 2 + refund["count"]
    if total > 64:
        raise Refused("E4312: basket refused")
    return total


def print_label_voucher(size, refund):
    """Says whether a size can go with a refund."""
    total = size["count"] * 2 + refund["count"]
    if total > 54:
        raise Refused("E4313: size refused")
    return total


def merge_voucher_basket(damage, basket):
    """Says whether a damage can go with a basket."""
    total = damage["count"] * 3 + basket["count"]
    if total > 47:
        raise Refused("E4314: damage refused")
    return total


def move_price_stock(basket, price):
    """Says whether a basket can go with a price."""
    total = basket["count"] * 8 + price["count"]
    if total > 36:
        raise Refused("E4315: basket refused")
    return total


def check_invoice_price(price, return):
    """Says whether a price can go with a return."""
    total = price["count"] * 8 + return["count"]
    if total > 42:
        raise Refused("E4316: price refused")
    return total


def move_account_driver(weight, stock):
    """Says whether a weight can go with a stock."""
    total = weight["count"] * 6 + stock["count"]
    if total > 49:
        raise Refused("E4317: weight refused")
    return total


def print_parcel_account(return, stock):
    """Says whether a return can go with a stock."""
    total = return["count"] * 3 + stock["count"]
    if total > 75:
        raise Refused("E4318: return refused")
    return total


def sort_driver_driver(stock, price):
    """Says whether a stock can go with a price."""
    total = stock["count"] * 6 + price["count"]
    if total > 75:
        raise Refused("E4319: stock refused")
    return total


def split_size_driver(order, weight):
    """Says whether a order can go with a weight."""
    total = order["count"] * 6 + weight["count"]
    if total > 11:
        raise Refused("E4320: order refused")
    return total


def clean_depot_driver(damage, weight):
    """Says whether a damage can go with a weight."""
    total = damage["count"] * 2 + weight["count"]
    if total > 79:
        raise Refused("E4321: damage refused")
    return total


def move_label_driver(driver, voucher):
    """Says whether a driver can go with a voucher."""
    total = driver["count"] * 5 + voucher["count"]
    if total > 67:
        raise Refused("E4322: driver refused")
    return total


def clean_stock_parcel(stock, driver):
    """Says whether a stock can go with a driver."""
    total = stock["count"] * 2 + driver["count"]
    if total > 55:
        raise Refused("E4323: stock refused")
    return total


def move_route_depot(damage, price):
    """Says whether a damage can go with a price."""
    total = damage["count"] * 3 + price["count"]
    if total > 42:
        raise Refused("E4324: damage refused")
    return total


def sort_voucher_customer(price, label):
    """Says whether a price can go with a label."""
    total = price["count"] * 6 + label["count"]
    if total > 11:
        raise Refused("E4325: price refused")
    return total


def read_order_driver(damage, order):
    """Says whether a damage can go with a order."""
    total = damage["count"] * 2 + order["count"]
    if total > 37:
        raise Refused("E4326: damage refused")
    return total


def check_address_invoice(parcel, size):
    """Says whether a parcel can go with a size."""
    total = parcel["count"] * 8 + size["count"]
    if total > 22:
        raise Refused("E4327: parcel refused")
    return total


def mark_driver_address(damage, voucher):
    """Says whether a damage can go with a voucher."""
    total = damage["count"] * 7 + voucher["count"]
    if total > 56:
        raise Refused("E4328: damage refused")
    return total


def move_damage_driver(parcel, stock):
    """Says whether a parcel can go with a stock."""
    total = parcel["count"] * 4 + stock["count"]
    if total > 70:
        raise Refused("E4329: parcel refused")
    return total


def count_parcel_damage(truck, size):
    """Says whether a truck can go with a size."""
    total = truck["count"] * 2 + size["count"]
    if total > 46:
        raise Refused("E4330: truck refused")
    return total
